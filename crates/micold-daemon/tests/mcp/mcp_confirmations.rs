//! T050 — the pending-confirmation registry (feature 034, FR-014; data-model TM5; edge cases
//! *Several windows*, *No window*, *Target changes while pending*).
//!
//! A destructive request an agent makes waits on `DaemonState::confirm`: every connected window is
//! asked, the first answer decides, and every way out withdraws the prompt from every window. Most
//! tests register fake windows straight on the state and read their push channels; the answer arm
//! and the replay to a window that connects later go through `serve_connection` over a duplex.
//!
//! The 60 s run on tokio's paused clock, so no test waits in real time.
//!
//! Feature 2349 (T008, T009): a prompt nobody answers in 60 s is retained for 10 minutes, the
//! call answers `pending` with its id, and a follow-up with `confirmation_id` gets the answer.
//! Tests through the tool server that step over 60 s or 10 min run on one thread, wait for the
//! prompt in real time, then pause the clock only to step over the bound.

use crate::mcp_support;

use crate::conn;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use conn::{connect, Client};
use futures_util::{SinkExt, StreamExt};
use mcp_support::{sid, state_over};
use micold_core::platform::mcp::errors::{ConfirmOutcomeKind, ConfirmationFailure, ErrorCategory};
use micold_core::platform::mcp::tools::{Operation, SessionRef};
use micold_core::platform::protocol::codec::Frame;
use micold_core::platform::protocol::messages::{
    ClientIdentity, ClientInstance, ClientMsg, ConfirmOperation, DaemonMsg,
};
use micold_core::sessions::session::SessionId;
use micold_daemon::platform::mcp::confirm::{
    Binding, CallKey, ConfirmOutcome, ConfirmRequest, ConfirmTarget, CONFIRM_TIMEOUT, RETAIN_PERIOD,
};
use micold_daemon::platform::state::DaemonState;
use tokio::sync::mpsc::UnboundedReceiver;

const CALLER: u128 = 1;
const TARGET: u128 = 2;

fn project() -> PathBuf {
    PathBuf::from("/p")
}

fn empty_state() -> (Arc<DaemonState>, tempfile::TempDir) {
    let store = tempfile::tempdir().unwrap();
    let state = state_over(vec![], store.path());
    (state, store)
}

fn window(state: &DaemonState) -> UnboundedReceiver<Frame<DaemonMsg>> {
    state
        .register(ClientIdentity::new("test", ClientInstance::current()))
        .1
}

fn stop_request() -> ConfirmRequest {
    ConfirmRequest {
        project: project(),
        caller: sid(CALLER),
        caller_label: "planner".into(),
        operation: ConfirmOperation::StopSession,
        target: ConfirmTarget::Session(sid(TARGET)),
        target_label: "reviewer".into(),
        loss: None,
        self_targeted: false,
    }
}

fn delete_worktree_request() -> ConfirmRequest {
    ConfirmRequest {
        project: project(),
        caller: sid(CALLER),
        caller_label: "planner".into(),
        operation: ConfirmOperation::DeleteWorktree {
            stop_sessions: true,
            delete_branch: true,
        },
        target: ConfirmTarget::Worktree {
            dir_name: "feat-x".into(),
        },
        target_label: "Feat X".into(),
        loss: None,
        self_targeted: false,
    }
}

/// The call [`stop_request`] stands for: `stop_session` of TARGET.
fn stop_key() -> CallKey {
    CallKey::of(
        "stop_session",
        &Operation::StopSession {
            session: Some(SessionRef(uuid::Uuid::from_u128(TARGET))),
        },
    )
}

/// Ask on a task of its own, as the tool handler will, so the test can answer meanwhile.
fn ask(
    state: &Arc<DaemonState>,
    request: ConfirmRequest,
) -> tokio::task::JoinHandle<ConfirmOutcome> {
    let state = Arc::clone(state);
    tokio::spawn(async move { state.confirm(request, stop_key(), Binding::None).await })
}

/// The next control message a window received, waiting for it.
async fn next(rx: &mut UnboundedReceiver<Frame<DaemonMsg>>) -> DaemonMsg {
    match rx.recv().await.expect("window channel open") {
        Frame::Control(msg) => msg,
        Frame::Grid(_) | Frame::Routed(_) => panic!("no grid or routed frame expected"),
    }
}

/// The prompt's id, asserting the message is a prompt.
pub(crate) fn prompt_id(msg: &DaemonMsg) -> u64 {
    match msg {
        DaemonMsg::ConfirmationRequested { id, .. } => *id,
        other => panic!("expected ConfirmationRequested, got {other:?}"),
    }
}

/// Nothing further is queued for this window.
async fn quiet(rx: &mut UnboundedReceiver<Frame<DaemonMsg>>) {
    tokio::task::yield_now().await;
    assert!(rx.try_recv().is_err(), "no further message expected");
}

#[tokio::test(start_paused = true)]
async fn every_window_receives_the_same_prompt_naming_caller_operation_and_target() {
    // U172
    let (state, _store) = empty_state();
    let mut a = window(&state);
    let mut b = window(&state);
    let pending = ask(&state, delete_worktree_request());

    let from_a = next(&mut a).await;
    let from_b = next(&mut b).await;
    assert_eq!(from_a, from_b, "every window is shown the same prompt");
    match from_a {
        DaemonMsg::ConfirmationRequested {
            project: p,
            caller,
            caller_label,
            operation,
            target_label,
            expires_in_ms,
            ..
        } => {
            assert_eq!(p, project());
            assert_eq!(caller, sid(CALLER));
            assert_eq!(caller_label, "planner");
            assert_eq!(
                operation,
                ConfirmOperation::DeleteWorktree {
                    stop_sessions: true,
                    delete_branch: true
                }
            );
            assert_eq!(target_label, "Feat X");
            assert_eq!(expires_in_ms, 60_000);
        }
        other => panic!("expected ConfirmationRequested, got {other:?}"),
    }
    pending.abort();
}

#[tokio::test(start_paused = true)]
async fn the_first_allow_decides_and_every_window_is_withdrawn() {
    // U173, U174
    let (state, _store) = empty_state();
    let mut a = window(&state);
    let mut b = window(&state);
    let pending = ask(&state, stop_request());
    let id = prompt_id(&next(&mut a).await);
    next(&mut b).await;

    state.answer_confirmation(id, true);

    assert_eq!(pending.await.unwrap(), ConfirmOutcome::Allowed);
    assert_eq!(next(&mut a).await, DaemonMsg::ConfirmationWithdrawn { id });
    assert_eq!(next(&mut b).await, DaemonMsg::ConfirmationWithdrawn { id });
}

#[tokio::test(start_paused = true)]
async fn a_second_answer_for_the_same_prompt_changes_nothing() {
    // U175
    let (state, _store) = empty_state();
    let mut a = window(&state);
    let pending = ask(&state, stop_request());
    let id = prompt_id(&next(&mut a).await);

    state.answer_confirmation(id, true);
    state.answer_confirmation(id, false);

    assert_eq!(pending.await.unwrap(), ConfirmOutcome::Allowed);
    assert_eq!(next(&mut a).await, DaemonMsg::ConfirmationWithdrawn { id });
    quiet(&mut a).await;
}

#[tokio::test(start_paused = true)]
async fn an_answer_for_an_unknown_prompt_changes_nothing() {
    // U176
    let (state, _store) = empty_state();
    let mut a = window(&state);
    let pending = ask(&state, stop_request());
    let id = prompt_id(&next(&mut a).await);

    state.answer_confirmation(id + 1000, true);
    quiet(&mut a).await;
    assert!(!pending.is_finished(), "the real prompt still waits");

    state.answer_confirmation(id, false);
    assert_eq!(pending.await.unwrap(), ConfirmOutcome::Declined(id));
}

#[tokio::test(start_paused = true)]
async fn a_decline_is_refused_by_policy_as_declined_by_the_user() {
    // U177
    let (state, _store) = empty_state();
    let mut a = window(&state);
    let pending = ask(&state, stop_request());
    let id = prompt_id(&next(&mut a).await);

    state.answer_confirmation(id, false);

    let outcome = pending.await.unwrap();
    assert_eq!(outcome, ConfirmOutcome::Declined(id));
    let refusal = outcome.into_result().unwrap_err();
    assert_eq!(refusal.category, ErrorCategory::RefusedByPolicy);
    assert!(
        refusal.message.contains("declined by the user"),
        "{}",
        refusal.message
    );
    assert_eq!(next(&mut a).await, DaemonMsg::ConfirmationWithdrawn { id });
}

/// The id and time left of a prompt, asserting the message is one.
fn prompt_id_and_time_left(msg: &DaemonMsg) -> (u64, u32) {
    match msg {
        DaemonMsg::ConfirmationRequested {
            id, expires_in_ms, ..
        } => (*id, *expires_in_ms),
        other => panic!("expected ConfirmationRequested, got {other:?}"),
    }
}

/// Whether a prompt is marked as one the agent no longer waits on (#2349 FR-013).
fn is_retained(msg: &DaemonMsg) -> bool {
    match msg {
        DaemonMsg::ConfirmationRequested { retained, .. } => *retained,
        other => panic!("expected ConfirmationRequested, got {other:?}"),
    }
}

#[tokio::test(start_paused = true)]
async fn no_answer_within_sixty_seconds_is_pending_and_the_prompt_is_retained() {
    // U178; 2349 US1 s1, s2 (FR-001, FR-002): the call answers `pending` with the prompt's id,
    // and the prompt is announced again with the same id and the 10 minutes left, not withdrawn.
    let (state, _store) = empty_state();
    let mut a = window(&state);
    let pending = ask(&state, stop_request());
    let first = next(&mut a).await;
    let id = prompt_id(&first);
    assert!(
        !is_retained(&first),
        "the first announcement is not retained"
    );

    tokio::time::advance(Duration::from_secs(60)).await;

    let outcome = pending.await.unwrap();
    assert_eq!(outcome, ConfirmOutcome::Pending(id));
    let error = outcome.into_result().unwrap_err();
    assert_eq!(error.category, ErrorCategory::NeedsConfirmation);
    assert_eq!(
        error.confirmation,
        Some(ConfirmationFailure {
            outcome: ConfirmOutcomeKind::Pending,
            id: Some(id)
        })
    );
    let again = next(&mut a).await;
    assert_eq!(prompt_id_and_time_left(&again), (id, 600_000));
    assert!(is_retained(&again), "the re-announcement is retained");
    quiet(&mut a).await;
}

#[tokio::test(start_paused = true)]
async fn a_window_that_connects_after_sixty_seconds_is_shown_the_retained_prompt() {
    // 2349 US1 s2 (FR-002): the replay carries the retained period's time left.
    let (state, _store) = empty_state();
    let mut first = window(&state);
    let pending = ask(&state, stop_request());
    let id = prompt_id(&next(&mut first).await);
    tokio::time::advance(CONFIRM_TIMEOUT).await;
    assert_eq!(pending.await.unwrap(), ConfirmOutcome::Pending(id));

    tokio::time::advance(Duration::from_secs(100)).await;
    let mut late = connect(&state).await;

    let replay = next_on_wire(&mut late).await;
    assert_eq!(prompt_id_and_time_left(&replay), (id, 500_000));
    assert!(is_retained(&replay), "the replay is retained");
}

#[tokio::test(start_paused = true)]
async fn a_retained_prompt_nobody_answers_is_withdrawn_after_ten_minutes_and_expires() {
    // 2349 FR-003, FR-012: withdrawn at 60 s + 10 min, and a follow-up then answers `expired`.
    let (state, _store) = empty_state();
    let mut a = window(&state);
    let pending = ask(&state, stop_request());
    let id = prompt_id(&next(&mut a).await);
    tokio::time::advance(CONFIRM_TIMEOUT).await;
    assert_eq!(pending.await.unwrap(), ConfirmOutcome::Pending(id));
    assert_eq!(prompt_id(&next(&mut a).await), id, "re-announced");

    tokio::time::advance(RETAIN_PERIOD - Duration::from_millis(1)).await;
    quiet(&mut a).await;
    tokio::time::advance(Duration::from_millis(1)).await;

    assert_eq!(next(&mut a).await, DaemonMsg::ConfirmationWithdrawn { id });
    let error = state
        .claim_confirmation(id, sid(CALLER), &stop_key())
        .unwrap_err();
    assert_eq!(error.category, ErrorCategory::NeedsConfirmation);
    assert_eq!(
        error.confirmation,
        Some(ConfirmationFailure {
            outcome: ConfirmOutcomeKind::Expired,
            id: Some(id)
        })
    );
}

#[tokio::test(start_paused = true)]
async fn an_allow_just_before_sixty_seconds_still_counts() {
    // U179
    let (state, _store) = empty_state();
    let mut a = window(&state);
    let pending = ask(&state, stop_request());
    let id = prompt_id(&next(&mut a).await);

    tokio::time::advance(Duration::from_millis(59_999)).await;
    state.answer_confirmation(id, true);

    assert_eq!(pending.await.unwrap(), ConfirmOutcome::Allowed);
}

#[tokio::test(start_paused = true)]
async fn with_no_window_connected_it_needs_confirmation_at_once_with_nothing_broadcast() {
    // U180
    let (state, _store) = empty_state();

    let outcome = state
        .confirm(stop_request(), stop_key(), Binding::None)
        .await;

    assert_eq!(outcome, ConfirmOutcome::NoWindow);
    assert_eq!(
        outcome.into_result().unwrap_err().category,
        ErrorCategory::NeedsConfirmation
    );
    // A window that connects now is shown nothing: no prompt was ever opened.
    let mut late = window(&state);
    quiet(&mut late).await;
}

#[tokio::test(start_paused = true)]
async fn a_target_session_that_goes_away_while_pending_is_not_found() {
    // U181
    let (state, _store) = empty_state();
    let mut a = window(&state);
    let pending = ask(&state, stop_request());
    let id = prompt_id(&next(&mut a).await);

    state.confirmations_session_gone(sid(TARGET));

    let outcome = pending.await.unwrap();
    assert_eq!(outcome, ConfirmOutcome::TargetGone(id));
    assert_eq!(
        outcome.into_result().unwrap_err().category,
        ErrorCategory::NotFound
    );
    assert_eq!(next(&mut a).await, DaemonMsg::ConfirmationWithdrawn { id });
}

#[tokio::test(start_paused = true)]
async fn a_target_worktree_that_goes_away_while_pending_is_not_found() {
    // U181, worktree half
    let (state, _store) = empty_state();
    let mut a = window(&state);
    let pending = ask(&state, delete_worktree_request());
    let id = prompt_id(&next(&mut a).await);

    // Another project's worktree of the same name is not this target.
    state.confirmations_worktree_gone(&PathBuf::from("/elsewhere"), "feat-x");
    quiet(&mut a).await;
    assert!(!pending.is_finished());

    state.confirmations_worktree_gone(&project(), "feat-x");

    assert_eq!(pending.await.unwrap(), ConfirmOutcome::TargetGone(id));
    assert_eq!(next(&mut a).await, DaemonMsg::ConfirmationWithdrawn { id });
}

#[tokio::test(start_paused = true)]
async fn a_caller_that_is_deleted_or_stopped_while_pending_is_not_found() {
    // U182, U183: both reach the registry as "the caller's session is gone".
    let (state, _store) = empty_state();
    let mut a = window(&state);
    let pending = ask(&state, delete_worktree_request());
    let id = prompt_id(&next(&mut a).await);

    // An unrelated session changes nothing.
    state.confirmations_session_gone(SessionId::from_uuid(uuid::Uuid::from_u128(99)));
    quiet(&mut a).await;

    state.confirmations_session_gone(sid(CALLER));

    assert_eq!(pending.await.unwrap(), ConfirmOutcome::TargetGone(id));
    assert_eq!(next(&mut a).await, DaemonMsg::ConfirmationWithdrawn { id });
}

#[tokio::test(start_paused = true)]
async fn a_request_whose_waiter_is_dropped_is_abandoned_and_withdrawn() {
    // U184: the HTTP handler's future is dropped when the agent's connection closes.
    let (state, _store) = empty_state();
    let mut a = window(&state);
    let pending = ask(&state, stop_request());
    let id = prompt_id(&next(&mut a).await);

    pending.abort();
    let _ = pending.await;

    assert_eq!(next(&mut a).await, DaemonMsg::ConfirmationWithdrawn { id });
    // And the id is dead: a late answer does nothing.
    state.answer_confirmation(id, true);
    quiet(&mut a).await;
}

async fn next_on_wire(client: &mut Client) -> DaemonMsg {
    loop {
        match client.next().await.expect("stream open").unwrap() {
            Frame::Control(DaemonMsg::CatalogChanged { .. }) => continue,
            Frame::Control(msg) => return msg,
            Frame::Grid(_) | Frame::Routed(_) => continue,
        }
    }
}

#[tokio::test(start_paused = true)]
async fn a_window_answers_over_the_wire() {
    // The `ConfirmationAnswer` arm of `route()`.
    let (state, _store) = empty_state();
    let mut client = connect(&state).await;
    let pending = ask(&state, stop_request());
    let id = prompt_id(&next_on_wire(&mut client).await);

    client
        .send(Frame::Control(ClientMsg::ConfirmationAnswer {
            id,
            allow: true,
        }))
        .await
        .unwrap();

    assert_eq!(pending.await.unwrap(), ConfirmOutcome::Allowed);
    assert_eq!(
        next_on_wire(&mut client).await,
        DaemonMsg::ConfirmationWithdrawn { id }
    );
}

#[tokio::test(start_paused = true)]
async fn a_window_that_connects_while_a_prompt_is_pending_receives_it_with_the_time_left() {
    // U185
    let (state, _store) = empty_state();
    let mut first = window(&state);
    let pending = ask(&state, stop_request());
    let id = prompt_id(&next(&mut first).await);

    tokio::time::advance(Duration::from_secs(10)).await;
    let mut late = connect(&state).await;

    match next_on_wire(&mut late).await {
        DaemonMsg::ConfirmationRequested {
            id: replayed,
            expires_in_ms,
            caller_label,
            ..
        } => {
            assert_eq!(replayed, id);
            assert_eq!(expires_in_ms, 50_000);
            assert_eq!(caller_label, "planner");
        }
        other => panic!("expected the pending prompt, got {other:?}"),
    }
    pending.abort();
}

// ---------------------------------------------------------------------------------------------
// End to end through `POST /mcp` and the real delete and stop paths (T050, U181–U184).
// ---------------------------------------------------------------------------------------------

pub(crate) mod through_the_tool_server {
    use super::*;
    use mcp_support::{add_worktree, credential, git, init_repo, serve_tool_server, session};
    use micold_core::sessions::session::{AiCli, TerminalMode};
    use serde_json::{json, Value};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    const AGENT: u128 = 11;
    const OTHER: u128 = 12;
    /// A second agent, for the calls another session makes.
    const THIRD: u128 = 13;

    struct Fixture {
        state: Arc<DaemonState>,
        addr: std::net::SocketAddr,
        _project: tempfile::TempDir,
        _store: tempfile::TempDir,
    }

    /// AGENT, OTHER and THIRD, in a project that is a git repository when `git` is.
    async fn serve(project: tempfile::TempDir, git: bool) -> Fixture {
        let store = tempfile::tempdir().unwrap();
        let state = state_over(
            vec![(
                project.path().to_path_buf(),
                git,
                [AGENT, OTHER, THIRD]
                    .map(|n| session(sid(n), None, TerminalMode::AiCli, AiCli::ClaudeCode))
                    .into(),
            )],
            store.path(),
        );
        if git {
            state.refresh_worktrees(project.path());
        }
        let addr = serve_tool_server(&state, store.path().join("mcp")).await;
        Fixture {
            state,
            addr,
            _project: project,
            _store: store,
        }
    }

    async fn fixture() -> Fixture {
        serve(tempfile::tempdir().unwrap(), false).await
    }

    fn request(addr: std::net::SocketAddr, bearer: &str, tool: &str, args: Value) -> Vec<u8> {
        let body = json!({
            "jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": {"name": tool, "arguments": args}
        })
        .to_string();
        format!(
            "POST /mcp HTTP/1.1\r\nHost: {addr}\r\nContent-Type: application/json\r\nAccept: \
             application/json, text/event-stream\r\nAuthorization: Bearer {bearer}\r\n\
             Content-Length: {}\r\n\r\n{body}",
            body.len()
        )
        .into_bytes()
    }

    /// `caller`'s call of `tool` with `args`, left waiting on a task; returns the call's result.
    fn call(f: &Fixture, caller: u128, tool: &str, args: Value) -> tokio::task::JoinHandle<Value> {
        let (addr, key, tool) = (f.addr, credential(&f.state, sid(caller)), tool.to_string());
        tokio::spawn(async move { mcp_support::call_tool(addr, &key, &tool, args).await })
    }

    /// The arguments of a `delete_session` of OTHER, repeating request `id` when given.
    fn delete_other_args(id: Option<u64>) -> Value {
        let mut args = json!({"session": sid(OTHER).0.to_string()});
        if let Some(id) = id {
            args["confirmation_id"] = json!(id);
        }
        args
    }

    /// A `delete_session` of OTHER by AGENT, left waiting on a task; returns the call's result.
    fn delete_other(f: &Fixture) -> tokio::task::JoinHandle<Value> {
        call(f, AGENT, "delete_session", delete_other_args(None))
    }

    /// AGENT's follow-up of request `id` for the `delete_session` of OTHER.
    fn follow_up_delete_other(f: &Fixture, id: u64) -> tokio::task::JoinHandle<Value> {
        call(f, AGENT, "delete_session", delete_other_args(Some(id)))
    }

    pub(crate) async fn within<T>(what: &str, fut: impl std::future::Future<Output = T>) -> T {
        tokio::time::timeout(Duration::from_secs(5), fut)
            .await
            .unwrap_or_else(|_| panic!("{what} within 5 s"))
    }

    pub(crate) fn category(result: &Value) -> &str {
        result["structuredContent"]["error"]["category"]
            .as_str()
            .unwrap_or_default()
    }

    pub(crate) fn message(result: &Value) -> &str {
        result["structuredContent"]["error"]["message"]
            .as_str()
            .unwrap_or_default()
    }

    /// The failure's `confirmation` object (`null` when it has none).
    pub(crate) fn confirmation(result: &Value) -> &Value {
        &result["structuredContent"]["error"]["confirmation"]
    }

    fn pending_message(id: u64) -> String {
        format!(
            "no answer in an application window within 60 seconds; the user can still answer \
             request {id} for 10 minutes: repeat this call with \"confirmation_id\": {id} to get \
             the answer"
        )
    }

    /// The call answered `needs_confirmation` with `outcome` for request `id`.
    pub(crate) fn assert_needs_confirmation(result: &Value, outcome: &str, id: u64) {
        assert_eq!(category(result), "needs_confirmation", "{result}");
        assert_eq!(
            confirmation(result),
            &json!({"outcome": outcome, "id": id}),
            "{result}"
        );
    }

    /// The call failed `invalid_input` for an id that is not this call's, with no confirmation.
    fn assert_not_this_calls(result: &Value, id: u64) {
        assert_eq!(category(result), "invalid_input", "{result}");
        assert_eq!(
            message(result),
            format!("no confirmation request {id} for this call"),
            "{result}"
        );
        assert!(confirmation(result).is_null(), "{result}");
    }

    /// Step the paused clock over `by` and let it run again.
    async fn step(by: Duration) {
        tokio::time::pause();
        tokio::time::advance(by).await;
        tokio::time::resume();
    }

    /// The next prompt or withdrawal a window received, within 5 s.
    pub(crate) async fn next_confirmation(
        rx: &mut UnboundedReceiver<Frame<DaemonMsg>>,
    ) -> DaemonMsg {
        within("a confirmation message", async {
            loop {
                match next(rx).await {
                    msg @ (DaemonMsg::ConfirmationRequested { .. }
                    | DaemonMsg::ConfirmationWithdrawn { .. }) => return msg,
                    _ => continue,
                }
            }
        })
        .await
    }

    /// The window was shown no prompt and no withdrawal in the last moments.
    pub(crate) async fn no_confirmation_message(rx: &mut UnboundedReceiver<Frame<DaemonMsg>>) {
        tokio::time::sleep(Duration::from_millis(300)).await;
        while let Ok(frame) = rx.try_recv() {
            if let Frame::Control(
                msg @ (DaemonMsg::ConfirmationRequested { .. }
                | DaemonMsg::ConfirmationWithdrawn { .. }),
            ) = frame
            {
                panic!("no confirmation message expected, got {msg:?}");
            }
        }
    }

    /// `call`, waited on until its prompt is in window `a` and then for 60 s unanswered: it
    /// answers `pending` with the prompt's id (US1 s1), and the prompt is announced again with the
    /// same id and the retained period left (s2). Returns the id.
    pub(crate) async fn left_pending(
        a: &mut UnboundedReceiver<Frame<DaemonMsg>>,
        call: tokio::task::JoinHandle<Value>,
    ) -> u64 {
        let first = next_confirmation(a).await;
        let id = prompt_id(&first);
        assert!(
            !is_retained(&first),
            "the first announcement is not retained"
        );
        step(CONFIRM_TIMEOUT).await;
        let result = within("the pending reply", call).await.unwrap();
        assert_needs_confirmation(&result, "pending", id);
        assert_eq!(message(&result), pending_message(id), "{result}");
        let re_announced = next_confirmation(a).await;
        assert!(
            is_retained(&re_announced),
            "the re-announcement is retained"
        );
        let (again, left) = prompt_id_and_time_left(&re_announced);
        assert_eq!(again, id, "announced again with the same id");
        assert!(
            (599_000..=600_000).contains(&left),
            "the retained period left: {left}"
        );
        id
    }

    fn exists(state: &DaemonState, session: SessionId) -> bool {
        state
            .catalog_snapshot()
            .projects
            .iter()
            .any(|p| p.sessions.iter().any(|s| s.id == session))
    }

    /// U184 (contracts/mcp-tools.md): the agent hangs up while waiting; the prompt is withdrawn
    /// from every window, and a late Allow performs nothing.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn closing_the_agents_connection_abandons_the_request_and_changes_nothing() {
        let f = fixture().await;
        let mut a = window(&f.state);
        let mut stream = tokio::net::TcpStream::connect(f.addr).await.unwrap();
        let key = credential(&f.state, sid(AGENT));
        stream
            .write_all(&request(
                f.addr,
                &key,
                "delete_session",
                json!({"session": sid(OTHER).0.to_string()}),
            ))
            .await
            .unwrap();
        let id = within("the prompt", async { prompt_id(&next(&mut a).await) }).await;

        drop(stream);

        assert_eq!(
            within("the withdrawal", next(&mut a)).await,
            DaemonMsg::ConfirmationWithdrawn { id }
        );
        f.state.answer_confirmation(id, true);
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert!(exists(&f.state, sid(OTHER)), "nothing was deleted");
    }

    /// U181 through the real path: the user deletes the target while the agent waits.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn the_user_deleting_the_target_while_pending_fails_the_request_not_found() {
        let f = fixture().await;
        let mut a = window(&f.state);
        let call = delete_other(&f);
        let id = within("the prompt", async { prompt_id(&next(&mut a).await) }).await;

        f.state.delete_session(sid(OTHER)).unwrap();

        let result = within("the reply", call).await.unwrap();
        assert_eq!(category(&result), "not_found", "{result}");
        assert_eq!(
            within("the withdrawal", next(&mut a)).await,
            DaemonMsg::ConfirmationWithdrawn { id }
        );
    }

    /// U182, U183 through the real paths: the caller is deleted, or stopped, while it waits.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn the_caller_deleted_or_stopped_while_pending_fails_the_request_not_found() {
        for delete in [false, true] {
            let f = fixture().await;
            let mut a = window(&f.state);
            let call = delete_other(&f);
            let id = within("the prompt", async { prompt_id(&next(&mut a).await) }).await;

            if delete {
                f.state.delete_session(sid(AGENT)).unwrap();
            } else {
                f.state.stop_session(sid(AGENT));
            }

            let result = within("the reply", call).await.unwrap();
            assert_eq!(category(&result), "not_found", "delete={delete}: {result}");
            let withdrawn = within("the withdrawal", async {
                loop {
                    if let DaemonMsg::ConfirmationWithdrawn { id: w } = next(&mut a).await {
                        return w;
                    }
                }
            })
            .await;
            assert_eq!(withdrawn, id);
            assert!(exists(&f.state, sid(OTHER)), "the target was not deleted");
        }
    }

    /// U173 end to end: an Allow performs the operation and the agent's open connection gets the
    /// reply.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn an_allowed_request_is_performed_and_answered_on_its_connection() {
        let f = fixture().await;
        let mut a = window(&f.state);
        let mut stream = tokio::net::TcpStream::connect(f.addr).await.unwrap();
        let key = credential(&f.state, sid(AGENT));
        stream
            .write_all(&request(
                f.addr,
                &key,
                "delete_session",
                json!({"session": sid(OTHER).0.to_string()}),
            ))
            .await
            .unwrap();
        let id = within("the prompt", async { prompt_id(&next(&mut a).await) }).await;
        f.state.answer_confirmation(id, true);
        let mut response = Vec::new();
        within("the reply", stream.read_to_end(&mut response))
            .await
            .unwrap();
        let text = String::from_utf8_lossy(&response);
        assert!(text.starts_with("HTTP/1.1 200"), "{text}");
        assert!(!exists(&f.state, sid(OTHER)), "deleted");
    }
    /// Review A (M5): a client that only shuts its sending side still reads a reply. The half-close
    /// reads as a hang-up, so the waiting request is abandoned and nothing is done.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_half_closed_connection_still_gets_a_reply() {
        let f = fixture().await;
        let mut a = window(&f.state);
        let mut stream = tokio::net::TcpStream::connect(f.addr).await.unwrap();
        let key = credential(&f.state, sid(AGENT));
        stream
            .write_all(&request(
                f.addr,
                &key,
                "delete_session",
                json!({"session": sid(OTHER).0.to_string()}),
            ))
            .await
            .unwrap();
        let id = within("the prompt", async { prompt_id(&next(&mut a).await) }).await;

        stream.shutdown().await.unwrap();

        let mut response = Vec::new();
        within("the reply", stream.read_to_end(&mut response))
            .await
            .unwrap();
        let text = String::from_utf8_lossy(&response);
        assert!(text.starts_with("HTTP/1.1 200"), "a reply: {text:?}");
        assert!(text.contains("\"isError\":true"), "{text}");
        assert_eq!(
            within("the withdrawal", next(&mut a)).await,
            DaemonMsg::ConfirmationWithdrawn { id }
        );
        assert!(exists(&f.state, sid(OTHER)), "nothing was deleted");
    }

    // -----------------------------------------------------------------------------------------
    // Feature 2349 (T008): the retained prompt and the follow-up with `confirmation_id`.
    // -----------------------------------------------------------------------------------------

    /// US1 s1, s2 (FR-001, FR-002): no answer in 60 s answers `pending` with the id and the
    /// contract's message; the prompt is announced again, not withdrawn, and nothing is deleted.
    #[tokio::test(flavor = "current_thread")]
    async fn an_unanswered_call_is_pending_with_its_id_and_the_prompt_stays() {
        let f = fixture().await;
        let mut a = window(&f.state);

        left_pending(&mut a, delete_other(&f)).await;

        no_confirmation_message(&mut a).await;
        assert!(exists(&f.state, sid(OTHER)), "nothing was deleted");
    }

    /// US1 s3 (FR-006, FR-008, FR-012, SC-003): a late allow alone deletes nothing; the
    /// follow-up with the id performs the delete with its normal result and no new prompt; a
    /// second follow-up with the id answers `expired`.
    #[tokio::test(flavor = "current_thread")]
    async fn a_late_allow_changes_nothing_until_the_follow_up_uses_it_once() {
        let f = fixture().await;
        let mut a = window(&f.state);
        let id = left_pending(&mut a, delete_other(&f)).await;

        f.state.answer_confirmation(id, true);
        assert_eq!(
            next_confirmation(&mut a).await,
            DaemonMsg::ConfirmationWithdrawn { id }
        );
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert!(
            exists(&f.state, sid(OTHER)),
            "an allow alone deletes nothing"
        );

        let result = within("the follow-up", follow_up_delete_other(&f, id))
            .await
            .unwrap();
        assert_eq!(result["isError"], json!(false), "{result}");
        assert!(!exists(&f.state, sid(OTHER)), "the follow-up deleted it");
        no_confirmation_message(&mut a).await;

        let again = within("the second follow-up", follow_up_delete_other(&f, id))
            .await
            .unwrap();
        assert_needs_confirmation(&again, "expired", id);
    }

    /// US1 s4 (FR-007): a follow-up while the prompt is unanswered waits, and the user's allow
    /// within its wait is its result.
    #[tokio::test(flavor = "current_thread")]
    async fn a_follow_up_while_unanswered_waits_for_the_answer() {
        let f = fixture().await;
        let mut a = window(&f.state);
        let id = left_pending(&mut a, delete_other(&f)).await;

        let follow_up = follow_up_delete_other(&f, id);
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert!(!follow_up.is_finished(), "the follow-up waits");
        f.state.answer_confirmation(id, true);

        let result = within("the follow-up", follow_up).await.unwrap();
        assert_eq!(result["isError"], json!(false), "{result}");
        assert!(!exists(&f.state, sid(OTHER)), "deleted");
    }

    /// US1 s4 (FR-007): a follow-up nobody answers within 60 s is `pending` again with the same
    /// id, and the prompt stays.
    #[tokio::test(flavor = "current_thread")]
    async fn a_follow_up_nobody_answers_is_pending_again_with_the_same_id() {
        let f = fixture().await;
        let mut a = window(&f.state);
        let id = left_pending(&mut a, delete_other(&f)).await;

        let follow_up = follow_up_delete_other(&f, id);
        tokio::time::sleep(Duration::from_millis(500)).await;
        step(CONFIRM_TIMEOUT).await;

        let result = within("the follow-up", follow_up).await.unwrap();
        assert_needs_confirmation(&result, "pending", id);
        assert_eq!(message(&result), pending_message(id), "{result}");
        no_confirmation_message(&mut a).await;
        assert!(exists(&f.state, sid(OTHER)), "nothing was deleted");
    }

    /// US1 s4, as amended by #2522: a call without the id after a timeout is a new request with a
    /// new prompt and id, and it withdraws the timed-out twin's retained prompt, so the window
    /// shows one dialog for the one call.
    #[tokio::test(flavor = "current_thread")]
    async fn a_call_without_the_id_after_a_timeout_opens_a_new_prompt() {
        let f = fixture().await;
        let mut a = window(&f.state);
        let first = left_pending(&mut a, delete_other(&f)).await;

        let again = delete_other(&f);
        assert_eq!(
            next_confirmation(&mut a).await,
            DaemonMsg::ConfirmationWithdrawn { id: first },
            "the timed-out twin's prompt is withdrawn"
        );
        let second = prompt_id(&next_confirmation(&mut a).await);
        assert_ne!(second, first, "a new prompt with a new id");
        f.state.answer_confirmation(second, true);
        assert_eq!(
            next_confirmation(&mut a).await,
            DaemonMsg::ConfirmationWithdrawn { id: second }
        );
        let result = within("the new call", again).await.unwrap();
        assert_eq!(result["isError"], json!(false), "{result}");
        assert!(!exists(&f.state, sid(OTHER)), "deleted");
    }

    /// FR-011: an unknown id, another session's id, and the id with another tool or other
    /// arguments each fail `invalid_input` with one message, open no prompt and perform nothing.
    #[tokio::test(flavor = "current_thread")]
    async fn a_follow_up_with_an_id_not_issued_for_this_call_is_invalid_input() {
        let f = fixture().await;
        let mut a = window(&f.state);
        let id = left_pending(&mut a, delete_other(&f)).await;
        let session = |n: u128| sid(n).0.to_string();

        for (caller, tool, args, asked) in [
            (
                AGENT,
                "delete_session",
                delete_other_args(Some(id + 1000)),
                id + 1000,
            ),
            (THIRD, "delete_session", delete_other_args(Some(id)), id),
            (AGENT, "stop_session", delete_other_args(Some(id)), id),
            (
                AGENT,
                "delete_session",
                json!({"session": session(THIRD), "confirmation_id": id}),
                id,
            ),
        ] {
            let result = within("the call", call(&f, caller, tool, args))
                .await
                .unwrap();
            assert_not_this_calls(&result, asked);
        }

        no_confirmation_message(&mut a).await;
        assert!(exists(&f.state, sid(OTHER)), "OTHER was not deleted");
        assert!(exists(&f.state, sid(THIRD)), "THIRD was not deleted");
    }

    /// Edge case *Agent's connection closes*: once the call returned `pending` its connection is
    /// closed, and the prompt stays; it is still answerable and its follow-up uses the allow.
    #[tokio::test(flavor = "current_thread")]
    async fn a_connection_closed_after_pending_leaves_the_prompt_retained() {
        let f = fixture().await;
        let mut a = window(&f.state);
        let id = left_pending(&mut a, delete_other(&f)).await;

        no_confirmation_message(&mut a).await;
        f.state.answer_confirmation(id, true);
        assert_eq!(
            next_confirmation(&mut a).await,
            DaemonMsg::ConfirmationWithdrawn { id },
            "the prompt was still shown"
        );
        let result = within("the follow-up", follow_up_delete_other(&f, id))
            .await
            .unwrap();
        assert_eq!(result["isError"], json!(false), "{result}");
    }

    /// Edge case *Agent's connection closes*: a follow-up that hangs up while it waits withdraws
    /// nothing; a later allow is kept for the next follow-up.
    #[tokio::test(flavor = "current_thread")]
    async fn a_connection_closed_during_a_follow_ups_wait_leaves_the_prompt_retained() {
        let f = fixture().await;
        let mut a = window(&f.state);
        let id = left_pending(&mut a, delete_other(&f)).await;
        let mut stream = tokio::net::TcpStream::connect(f.addr).await.unwrap();
        let key = credential(&f.state, sid(AGENT));
        stream
            .write_all(&request(
                f.addr,
                &key,
                "delete_session",
                delete_other_args(Some(id)),
            ))
            .await
            .unwrap();
        tokio::time::sleep(Duration::from_millis(500)).await;

        drop(stream);

        no_confirmation_message(&mut a).await;
        assert!(exists(&f.state, sid(OTHER)), "nothing was deleted");
        f.state.answer_confirmation(id, true);
        assert_eq!(
            next_confirmation(&mut a).await,
            DaemonMsg::ConfirmationWithdrawn { id },
            "the prompt was still shown"
        );
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert!(
            exists(&f.state, sid(OTHER)),
            "the allow alone deletes nothing"
        );
        let result = within("the next follow-up", follow_up_delete_other(&f, id))
            .await
            .unwrap();
        assert_eq!(result["isError"], json!(false), "{result}");
        assert!(!exists(&f.state, sid(OTHER)), "deleted");
    }

    /// SC-001: an allow given just before 60 s + 10 min is applied by the follow-up, with no
    /// second prompt.
    #[tokio::test(flavor = "current_thread")]
    async fn an_allow_just_before_the_retained_period_ends_is_applied_by_the_follow_up() {
        let f = fixture().await;
        let mut a = window(&f.state);
        let id = left_pending(&mut a, delete_other(&f)).await;

        tokio::time::pause();
        tokio::time::advance(RETAIN_PERIOD - Duration::from_secs(1)).await;
        f.state.answer_confirmation(id, true);
        tokio::time::resume();

        let result = within("the follow-up", follow_up_delete_other(&f, id))
            .await
            .unwrap();
        assert_eq!(result["isError"], json!(false), "{result}");
        assert!(!exists(&f.state, sid(OTHER)), "deleted");
        assert_eq!(
            next_confirmation(&mut a).await,
            DaemonMsg::ConfirmationWithdrawn { id }
        );
        no_confirmation_message(&mut a).await;
    }

    /// SC-001, FR-003: an allow at 60 s + 10 min comes after the expiry: the prompt is withdrawn
    /// once, and the follow-up answers `expired` and deletes nothing.
    #[tokio::test(flavor = "current_thread")]
    async fn an_allow_at_the_end_of_the_retained_period_is_too_late() {
        let f = fixture().await;
        let mut a = window(&f.state);
        let id = left_pending(&mut a, delete_other(&f)).await;

        tokio::time::pause();
        tokio::time::advance(RETAIN_PERIOD).await;
        f.state.answer_confirmation(id, true);
        tokio::time::resume();

        let result = within("the follow-up", follow_up_delete_other(&f, id))
            .await
            .unwrap();
        assert_needs_confirmation(&result, "expired", id);
        assert!(exists(&f.state, sid(OTHER)), "nothing was deleted");
        assert_eq!(
            next_confirmation(&mut a).await,
            DaemonMsg::ConfirmationWithdrawn { id }
        );
        no_confirmation_message(&mut a).await;
    }

    /// Edge case *Two agents, same target*: each caller gets its own prompt and id; allowing one
    /// does not allow the other, whose prompt stays shown.
    #[tokio::test(flavor = "current_thread")]
    async fn two_agents_asking_about_one_target_get_their_own_prompts() {
        let f = fixture().await;
        let mut a = window(&f.state);
        let mine = delete_other(&f);
        let mine_id = prompt_id(&next_confirmation(&mut a).await);
        let theirs = call(&f, THIRD, "delete_session", delete_other_args(None));
        let theirs_id = prompt_id(&next_confirmation(&mut a).await);
        assert_ne!(mine_id, theirs_id, "a prompt and an id each");
        step(CONFIRM_TIMEOUT).await;
        let result = within("AGENT's reply", mine).await.unwrap();
        assert_needs_confirmation(&result, "pending", mine_id);
        let result = within("THIRD's reply", theirs).await.unwrap();
        assert_needs_confirmation(&result, "pending", theirs_id);
        for _ in 0..2 {
            prompt_id(&next_confirmation(&mut a).await);
        }

        f.state.answer_confirmation(mine_id, true);

        assert_eq!(
            next_confirmation(&mut a).await,
            DaemonMsg::ConfirmationWithdrawn { id: mine_id }
        );
        no_confirmation_message(&mut a).await;
        let result = within(
            "THIRD's follow-up with AGENT's id",
            call(
                &f,
                THIRD,
                "delete_session",
                delete_other_args(Some(mine_id)),
            ),
        )
        .await
        .unwrap();
        assert_not_this_calls(&result, mine_id);
        let theirs = call(
            &f,
            THIRD,
            "delete_session",
            delete_other_args(Some(theirs_id)),
        );
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert!(!theirs.is_finished(), "THIRD's request still waits");
        assert!(exists(&f.state, sid(OTHER)), "nothing was deleted yet");

        let result = within("AGENT's follow-up", follow_up_delete_other(&f, mine_id))
            .await
            .unwrap();
        assert_eq!(result["isError"], json!(false), "{result}");
        let result = within("THIRD's follow-up", theirs).await.unwrap();
        assert_eq!(category(&result), "not_found", "{result}");
    }

    // -----------------------------------------------------------------------------------------
    // Feature 2349 (T009): `delete_worktree` follow-ups.
    // -----------------------------------------------------------------------------------------

    /// A git project with worktree `w` on branch `w`, no session in it; returns its folder.
    async fn worktree_fixture() -> (Fixture, PathBuf) {
        let project = tempfile::tempdir().unwrap();
        init_repo(project.path());
        let dir = add_worktree(project.path(), "w");
        (serve(project, true).await, dir)
    }

    /// Worktree `w`'s folder and branch are both still there.
    fn assert_worktree_kept(f: &Fixture, dir: &std::path::Path) {
        assert!(dir.is_dir(), "the worktree is still there");
        git(
            f._project.path(),
            &["rev-parse", "--verify", "-q", "refs/heads/w"],
        );
    }

    /// AGENT's `delete_worktree` of `w` with `args` left pending, then allowed late; returns the
    /// request id.
    async fn delete_w_allowed_late(
        f: &Fixture,
        a: &mut UnboundedReceiver<Frame<DaemonMsg>>,
        args: Value,
    ) -> u64 {
        let id = left_pending(a, call(f, AGENT, "delete_worktree", args)).await;
        f.state.answer_confirmation(id, true);
        assert_eq!(
            next_confirmation(a).await,
            DaemonMsg::ConfirmationWithdrawn { id }
        );
        id
    }

    /// US1 s6 (FR-011): a prompt shown for `delete_branch: false`, allowed late, does not cover a
    /// follow-up with `delete_branch: true`.
    #[tokio::test(flavor = "current_thread")]
    async fn delete_worktree_follow_up_with_another_delete_branch_is_invalid_input() {
        let (f, dir) = worktree_fixture().await;
        let mut a = window(&f.state);
        let id =
            delete_w_allowed_late(&f, &mut a, json!({"worktree": "w", "delete_branch": false}))
                .await;

        let result = within(
            "the follow-up",
            call(
                &f,
                AGENT,
                "delete_worktree",
                json!({"worktree": "w", "delete_branch": true, "confirmation_id": id}),
            ),
        )
        .await
        .unwrap();

        assert_not_this_calls(&result, id);
        assert_worktree_kept(&f, &dir);
    }

    /// US1 s7 (FR-017): an uncommitted file added after the prompt makes the follow-up a
    /// `conflict` with no `confirmation` object; nothing is deleted and the allow is used up.
    #[tokio::test(flavor = "current_thread")]
    async fn delete_worktree_follow_up_after_the_worktree_changed_is_a_conflict() {
        let (f, dir) = worktree_fixture().await;
        let mut a = window(&f.state);
        let args = json!({"worktree": "w"});
        let id = delete_w_allowed_late(&f, &mut a, args.clone()).await;
        std::fs::write(dir.join("new.txt"), "uncommitted").unwrap();
        let mut follow_up = args;
        follow_up["confirmation_id"] = json!(id);

        let result = within(
            "the follow-up",
            call(&f, AGENT, "delete_worktree", follow_up.clone()),
        )
        .await
        .unwrap();

        assert_eq!(category(&result), "conflict", "{result}");
        assert_eq!(
            message(&result),
            "the worktree changed since the prompt (uncommitted files or unpushed commits \
             differ); make the call again without confirmation_id to ask again",
            "{result}"
        );
        assert!(confirmation(&result).is_null(), "{result}");
        assert_worktree_kept(&f, &dir);
        let again = within(
            "the second follow-up",
            call(&f, AGENT, "delete_worktree", follow_up),
        )
        .await
        .unwrap();
        assert_needs_confirmation(&again, "expired", id);
        assert_worktree_kept(&f, &dir);
    }
}
