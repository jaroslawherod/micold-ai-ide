//! #3180: `POST /command`, the tool server's route for the `micold` command. A call answers as the
//! same call on `/mcp` does, with the same rules, dialogs and log lines; only a tool that the
//! session's rules always ask about, and that shows no dialog, is refused with the MCP call to use.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::future::BoxFuture;
use micold_core::coordination::coordinator_permissions;
use micold_core::platform::mcp::command::{list_document, tool_document};
use micold_core::platform::mcp::peer::{PeerError, PeerOp, PeerReply};
use micold_core::platform::protocol::codec::Frame;
use micold_core::platform::protocol::messages::{CoordinatorCallError, DaemonMsg};
use micold_core::platform::protocol::routing::WireDaemonId;
use micold_core::sessions::session::{AiCli, Session, SessionKind, TerminalMode};
use micold_core::workspaces::project_identity::ProjectIdentity;
use micold_daemon::platform::mcp::peer::PeerGateway;
use micold_daemon::platform::state::DaemonState;
use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::mpsc::UnboundedReceiver;

use super::mcp_confirmations::prompt_id;
use super::mcp_confirmations::through_the_tool_server::{
    confirmation, left_pending, next_confirmation, no_confirmation_message, within,
};
use super::mcp_role_rules::block;
use crate::mcp_support::*;

const MCP: &str = "/mcp";
const COMMAND: &str = "/command";

/// A worker in the project root, which sees every worktree and session of its project.
const WORKER: u128 = 1;
const COORDINATOR: u128 = 2;
/// A structured session: over MCP it is offered the permission prompt tool too.
const STRUCTURED: u128 = 3;

struct Fixture {
    state: Arc<DaemonState>,
    addr: std::net::SocketAddr,
    project: tempfile::TempDir,
    _store: tempfile::TempDir,
}

/// The project with worktrees `a` and `b`, and `config` as the daemon's configuration.
async fn fixture(config: &str) -> Fixture {
    fixture_of(config, WORKER, COORDINATOR).await
}

async fn fixture_of(config: &str, worker: u128, coordinator: u128) -> Fixture {
    log();
    let project = tempfile::tempdir().unwrap();
    let store = tempfile::tempdir().unwrap();
    init_repo(project.path());
    add_worktree(project.path(), "a");
    add_worktree(project.path(), "b");
    let ai = |id| -> Session { session(sid(id), None, TerminalMode::AiCli, AiCli::ClaudeCode) };
    let mut sessions = vec![ai(worker), ai(coordinator), ai(STRUCTURED)];
    let standing = serde_json::from_value(json!({"role": "coordinator", "depth": 0}));
    sessions[1].standing = Some(standing.unwrap());
    sessions[2].kind = SessionKind::Structured;
    let state = state_over(
        vec![(project.path().to_path_buf(), true, sessions)],
        store.path(),
    );
    state.refresh_worktrees(project.path());
    state.set_config(open_gate_config(config));
    let addr = serve_tool_server_as_is(&state, store.path().join("mcp")).await;
    Fixture {
        state,
        addr,
        project,
        _store: store,
    }
}

impl Fixture {
    fn key(&self, caller: u128) -> String {
        credential(&self.state, sid(caller))
    }

    async fn call(&self, route: &str, caller: u128, tool: &str, args: Value) -> Value {
        call_tool_at(self.addr, route, &self.key(caller), tool, args).await
    }

    /// The call left waiting on a task.
    fn spawn(
        &self,
        route: &'static str,
        caller: u128,
        tool: &'static str,
        args: Value,
    ) -> tokio::task::JoinHandle<Value> {
        let (addr, key) = (self.addr, self.key(caller));
        tokio::spawn(async move { call_tool_at(addr, route, &key, tool, args).await })
    }

    async fn offer(&self, route: &str, caller: u128) -> Value {
        let list = r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#;
        let (status, body) = post_to(self.addr, route, Some(&self.key(caller)), list).await;
        assert_eq!(status, 200, "{body}");
        serde_json::from_str::<Value>(&body).unwrap()["result"].take()
    }

    fn has_worktree(&self, name: &str) -> bool {
        self.project
            .path()
            .join(".claude/worktrees")
            .join(name)
            .is_dir()
    }

    fn with_orchestrator(&self) -> Arc<Orchestrator> {
        let orchestrator = Arc::new(Orchestrator {
            own: WireDaemonId::new("d1").unwrap(),
            asked: Mutex::default(),
        });
        self.state.set_peer_gateway(Some(orchestrator.clone()));
        orchestrator
    }

    /// A hook receiver that holds `ask` as the coordinator's rules, as the session's start makes it.
    async fn hold_rules(&self, ask: &[String]) {
        let (hooks, _listener) =
            micold_daemon::sessions::hooks::HookReceiver::bind(self._store.path().join("hooks"))
                .await
                .unwrap();
        hooks.set_coordinator_rules(
            sid(COORDINATOR),
            coordinator_permissions::resolve(self.project.path(), None, Some(ask)),
        );
        self.state.set_hooks(hooks);
    }
}

/// An orchestrator that answers every coordinator call with `{"served": <tool>}`.
struct Orchestrator {
    own: WireDaemonId,
    asked: Mutex<Vec<(String, Value)>>,
}

impl PeerGateway for Orchestrator {
    fn own_daemon(&self) -> &WireDaemonId {
        &self.own
    }

    fn call(&self, _: ProjectIdentity, _: PeerOp) -> BoxFuture<'_, Result<PeerReply, PeerError>> {
        unreachable!("no peer is asked")
    }

    fn coordinator_call(
        &self,
        _session: String,
        tool: String,
        args: String,
    ) -> BoxFuture<'_, Result<String, CoordinatorCallError>> {
        let args = serde_json::from_str(&args).unwrap();
        self.asked.lock().unwrap().push((tool.clone(), args));
        Box::pin(async move { Ok(json!({ "served": tool }).to_string()) })
    }
}

fn error(result: &Value) -> &Value {
    assert_eq!(result["isError"], true, "{result}");
    &result["structuredContent"]["error"]
}

// --- US1: a command call is the MCP call ---

#[tokio::test]
async fn the_route_takes_the_credential_limit_and_form_of_mcp() {
    let f = fixture("").await;
    let key = f.key(WORKER);
    let ping = r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#;
    let long = format!(
        r#"{{"jsonrpc":"2.0","id":1,"method":"ping","params":"{}"}}"#,
        "x".repeat(1024 * 1024)
    );
    for (bearer, body, status) in [
        (None, ping, 401),
        (Some("0000000000000000deadbeef00000000"), ping, 401),
        (Some(key.as_str()), ping, 200),
        (Some(key.as_str()), "{", 200),
        (Some(key.as_str()), "[]", 200),
        (Some(key.as_str()), long.as_str(), 413),
    ] {
        let command = post_to(f.addr, COMMAND, bearer, body).await;
        assert_eq!(command.0, status, "{}", command.1);
        assert_eq!(command, post_to(f.addr, MCP, bearer, body).await);
    }
    let get = b"GET /command HTTP/1.1\r\nHost: x\r\n\r\n";
    assert_eq!(raw_request(f.addr, get).await.0, 405);
}

#[tokio::test]
async fn a_call_answers_as_the_mcp_call_does() {
    let f = fixture("").await;
    for caller in [WORKER, COORDINATOR, STRUCTURED] {
        for (tool, args) in [
            ("whoami", json!({})),
            ("list_sessions", json!({})),
            ("list_worktrees", json!({})),
            ("get_session", json!({"session": sid(WORKER).0.to_string()})),
            ("get_session", json!({"session": sid(99).0.to_string()})),
            ("get_session", json!({"session": 7})),
            ("whoami", json!({"no_such": 1})),
            ("no_such_tool", json!({})),
        ] {
            let command = f.call(COMMAND, caller, tool, args.clone()).await;
            let mcp = f.call(MCP, caller, tool, args).await;
            assert_eq!(command, mcp, "{tool} of {caller}");
        }
    }
}

#[tokio::test]
async fn text_arrives_unchanged() {
    let f = fixture("").await;
    let orchestrator = f.with_orchestrator();
    let args = json!({"brief": "it's \"q\" $HOME `x`\n\tnew line \\n \u{fc}\u{1f600}",
        "project": "app", "title": "T"});
    let result = f
        .call(COMMAND, COORDINATOR, "enqueue_task", args.clone())
        .await;
    assert_eq!(result["isError"], false, "{result}");
    let asked = orchestrator.asked.lock().unwrap().clone();
    assert_eq!(asked, [("enqueue_task".to_owned(), args)]);
}

#[tokio::test]
async fn the_permission_prompt_tool_is_unknown_in_every_kind_of_session() {
    let f = fixture("").await;
    for caller in [WORKER, COORDINATOR, STRUCTURED] {
        let offer = f.offer(COMMAND, caller).await;
        assert!(!offer.to_string().contains("\"permission_prompt\""));
        let args = json!({"tool_name": "Bash", "input": {}});
        let result = f.call(COMMAND, caller, "permission_prompt", args).await;
        assert_eq!(error(&result)["category"], "invalid_input", "{result}");
        assert_eq!(
            error(&result)["message"],
            "unknown tool \"permission_prompt\""
        );
    }
}

#[tokio::test]
async fn the_documents_match_what_mcp_offers() {
    let f = fixture("").await;
    for caller in [WORKER, COORDINATOR, STRUCTURED] {
        let (command, mut mcp) = (f.offer(COMMAND, caller).await, f.offer(MCP, caller).await);
        let tools = mcp["tools"].as_array_mut().unwrap();
        assert_eq!(
            tools.iter().any(|t| t["name"] == "permission_prompt"),
            caller == STRUCTURED
        );
        tools.retain(|t| t["name"] != "permission_prompt");
        assert_eq!(command, mcp);
        let list = list_document(&command).unwrap();
        assert_eq!(
            list["tools"].as_array().unwrap().len(),
            mcp["tools"].as_array().unwrap().len()
        );
        for tool in mcp["tools"].as_array().unwrap() {
            let name = tool["name"].as_str().unwrap();
            let one = tool_document(&command, name).unwrap().unwrap();
            assert_eq!(one["description"], tool["description"]);
            assert_eq!(one["inputSchema"], tool["inputSchema"]);
        }
    }
}

#[tokio::test]
async fn calls_at_the_same_time_act_each_as_their_own_session() {
    let f = fixture("").await;
    let calls: Vec<_> = (0..20)
        .map(|n| {
            let caller = if n % 2 == 0 { WORKER } else { COORDINATOR };
            let route = if n % 5 == 0 { MCP } else { COMMAND };
            (caller, f.spawn(route, caller, "whoami", json!({})))
        })
        .collect();
    for (caller, call) in calls {
        let result = call.await.unwrap();
        assert_eq!(
            result["structuredContent"]["session"],
            sid(caller).0.to_string(),
            "{result}"
        );
    }
}

// --- US2: the same rules ---

#[tokio::test]
async fn a_blocked_role_row_refuses_both_calls_alike() {
    let f = fixture(&block(&["worker_create_worktree"])).await;
    let args = json!({"branch": "x", "name": "x"});
    let command = f
        .call(COMMAND, WORKER, "create_worktree", args.clone())
        .await;
    assert_eq!(error(&command)["code"], "worker_create_worktree");
    assert_eq!(command, f.call(MCP, WORKER, "create_worktree", args).await);
    assert!(!f.has_worktree("x"));
}

fn delete(worktree: &str) -> Value {
    json!({ "worktree": worktree })
}

#[tokio::test]
async fn a_workers_deletion_shows_the_dialog_and_does_what_the_user_says() {
    let f = fixture("").await;
    let mut window = fake_window(&f.state);
    for (worktree, allow) in [("a", true), ("b", false)] {
        let call = f.spawn(COMMAND, WORKER, "delete_worktree", delete(worktree));
        let id = prompt_id(&next_confirmation(&mut window).await);
        f.state.answer_confirmation(id, allow);
        let result = within("the answer", call).await.unwrap();
        assert_eq!(result["isError"], !allow, "{result}");
        assert_eq!(f.has_worktree(worktree), !allow);
        if !allow {
            assert_eq!(confirmation(&result)["outcome"], "declined", "{result}");
        }
        // The dialog's withdrawal.
        next_confirmation(&mut window).await;
    }
}

#[tokio::test]
async fn an_unanswered_request_is_followed_up_by_either_way_and_done_once() {
    for (first, second) in [(COMMAND, MCP), (MCP, COMMAND)] {
        let f = fixture("").await;
        let mut window = fake_window(&f.state);
        let call = f.spawn(first, WORKER, "delete_worktree", delete("a"));
        let id = left_pending(&mut window, call).await;
        assert!(f.has_worktree("a"));
        f.state.answer_confirmation(id, true);
        let mut follow_up = delete("a");
        follow_up["confirmation_id"] = json!(id);
        let done = f
            .call(second, WORKER, "delete_worktree", follow_up.clone())
            .await;
        assert_eq!(done["isError"], false, "{done}");
        assert!(!f.has_worktree("a"));
        let again = f.call(first, WORKER, "delete_worktree", follow_up).await;
        assert_eq!(again["isError"], true, "{again}");
    }
}

#[tokio::test]
async fn a_command_that_is_stopped_closes_its_dialog() {
    let f = fixture("").await;
    let mut window = fake_window(&f.state);
    let body = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": {"name": "delete_worktree", "arguments": delete("a")}})
    .to_string();
    let request = format!(
        "POST /command HTTP/1.1\r\nHost: x\r\nAuthorization: Bearer {}\r\nContent-Length: {}\r\n\r\n{body}",
        f.key(WORKER),
        body.len()
    );
    let mut stream = tokio::net::TcpStream::connect(f.addr).await.unwrap();
    stream.write_all(request.as_bytes()).await.unwrap();
    let id = prompt_id(&next_confirmation(&mut window).await);
    drop(stream);
    match next_confirmation(&mut window).await {
        DaemonMsg::ConfirmationWithdrawn { id: gone, .. } => assert_eq!(gone, id),
        other => panic!("{other:?}"),
    }
    assert!(f.has_worktree("a"));
}

/// The audit lines of `caller`, without their time.
fn audit_lines(caller: u128) -> Vec<String> {
    log_lines_for(sid(caller))
        .iter()
        .filter(|line| line.contains("micold::mcp") && line.contains("tool call"))
        .map(|line| line.split_once("micold::mcp").unwrap().1.to_owned())
        .collect()
}

#[tokio::test]
async fn a_changing_call_leaves_the_lines_of_the_mcp_call() {
    let (worker, coordinator) = (0x3180_0001, 0x3180_0002);
    let f = fixture_of("", worker, coordinator).await;
    let rename = |name: &str| json!({"worktree": "a", "display_name": name});
    f.call(MCP, worker, "rename_worktree", rename("One")).await;
    let mcp = audit_lines(worker);
    assert_eq!(mcp.len(), 1, "{mcp:?}");
    f.call(COMMAND, worker, "rename_worktree", rename("One"))
        .await;
    let both = audit_lines(worker);
    assert_eq!(both, [mcp[0].clone(), mcp[0].clone()]);

    let orchestrator = f.with_orchestrator();
    for route in [MCP, COMMAND] {
        let args = json!({"project": "app", "brief": "b"});
        f.call(route, coordinator, "enqueue_task", args).await;
    }
    assert_eq!(orchestrator.asked.lock().unwrap().len(), 2);
    assert_eq!(audit_lines(coordinator), Vec::<String>::new());
}

/// Assert that `caller`'s command call of `tool` is refused as MCP-only and does nothing.
async fn assert_mcp_only(
    f: &Fixture,
    window: &mut UnboundedReceiver<Frame<DaemonMsg>>,
    caller: u128,
    tool: &str,
    args: Value,
) {
    let result = f.call(COMMAND, caller, tool, args).await;
    let error = error(&result);
    assert_eq!(error["code"], "mcp_only", "{tool}: {result}");
    assert_eq!(error["category"], "refused_by_policy", "{tool}");
    assert_eq!(
        error["next"],
        format!("call the MCP tool `mcp__micold__{tool}` with the same inputs")
    );
    no_confirmation_message(window).await;
}

const COORDINATORS_MCP_ONLY: [&str; 3] = ["close_unit", "cancel_task", "delete_worktree"];

fn args_of(tool: &str) -> Value {
    match tool {
        "close_unit" => json!({"session": "s"}),
        "cancel_task" => json!({"task": "t"}),
        _ => delete("a"),
    }
}

/// No rules are held here, as for a session resumed after a daemon restart: they are resolved again.
#[tokio::test]
async fn a_coordinators_tools_without_a_dialog_are_for_mcp_only() {
    let coordinator = 0x3180_0003;
    let f = fixture_of("", WORKER, coordinator).await;
    let orchestrator = f.with_orchestrator();
    let mut window = fake_window(&f.state);
    for tool in COORDINATORS_MCP_ONLY {
        assert_mcp_only(&f, &mut window, coordinator, tool, args_of(tool)).await;
        let line = audit_lines(coordinator).pop().expect("an audit line");
        assert!(line.contains(tool), "{line}");
        assert!(line.contains("outcome=refused_by_policy"), "{line}");
    }
    assert_eq!(audit_lines(coordinator).len(), 3);
    assert!(orchestrator.asked.lock().unwrap().is_empty());
    assert!(f.has_worktree("a"));
    for tool in COORDINATORS_MCP_ONLY {
        let result = f.call(MCP, coordinator, tool, args_of(tool)).await;
        assert_eq!(result["structuredContent"], json!({"served": tool}));
        let result = f.call(COMMAND, WORKER, tool, args_of("close_unit")).await;
        assert_ne!(result["structuredContent"]["error"]["code"], "mcp_only");
    }
}

/// The link to the orchestrator comes up right after the command's call was checked: the call goes on
/// without the orchestrator, which would delete unasked, and so shows the dialog. One blocking
/// thread and this one thread of the runtime put the steps in that order.
#[test]
fn a_link_that_comes_up_during_the_check_does_not_skip_the_dialog() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .max_blocking_threads(1)
        .build()
        .unwrap();
    runtime.block_on(async {
        let f = fixture("").await;
        let mut window = fake_window(&f.state);
        let (release, held) = std::sync::mpsc::channel::<()>();
        let hold = tokio::task::spawn_blocking(move || held.recv().unwrap());
        let call = tokio::spawn(micold_daemon::platform::mcp::tools::call_by_command(
            Arc::clone(&f.state),
            sid(COORDINATOR),
            "delete_worktree".to_owned(),
            delete("a"),
            Default::default(),
        ));
        // The call runs until its check waits for the blocking thread.
        tokio::task::yield_now().await;
        let orchestrator = Arc::new(Orchestrator {
            own: WireDaemonId::new("d1").unwrap(),
            asked: Mutex::default(),
        });
        let (state, gateway) = (Arc::clone(&f.state), orchestrator.clone());
        let (linked, link) = std::sync::mpsc::channel();
        tokio::task::spawn_blocking(move || {
            state.set_peer_gateway(Some(gateway));
            linked.send(()).unwrap();
        });
        release.send(()).unwrap();
        link.recv().unwrap();
        hold.await.unwrap();

        let id = prompt_id(&next_confirmation(&mut window).await);
        f.state.answer_confirmation(id, false);
        let (result, _) = within("the answer", call).await.unwrap();
        assert!(result.is_err(), "{result:?}");
        assert!(orchestrator.asked.lock().unwrap().is_empty());
        assert!(f.has_worktree("a"));
    });
}

/// Without an orchestrator a coordinator's `delete_worktree` shows the dialog, and a tool with a
/// dialog always does.
#[tokio::test]
async fn a_coordinators_tool_with_a_dialog_shows_it() {
    let f = fixture("").await;
    let mut window = fake_window(&f.state);
    let session = json!({"session": sid(WORKER).0.to_string()});
    for (tool, args) in [
        ("delete_worktree", delete("a")),
        ("delete_session", session),
    ] {
        let call = f.spawn(COMMAND, COORDINATOR, tool, args);
        let id = prompt_id(&next_confirmation(&mut window).await);
        f.state.answer_confirmation(id, false);
        let result = within("the answer", call).await.unwrap();
        assert_eq!(confirmation(&result)["outcome"], "declined", "{result}");
        next_confirmation(&mut window).await;
    }
}

#[tokio::test]
async fn a_wildcard_rule_counts_for_every_tool_it_covers() {
    let held = fixture("").await;
    held.hold_rules(&["mcp__micold".to_owned()]).await;
    let configured = fixture("[coordinator]\nask = [\"mcp__micold__*\"]\n").await;
    for f in [&held, &configured] {
        let mut window = fake_window(&f.state);
        for tool in ["whoami", "list_sessions", "close_unit", "rename_worktree"] {
            assert_mcp_only(f, &mut window, COORDINATOR, tool, json!({})).await;
        }
        let unknown = f
            .call(COMMAND, COORDINATOR, "no_such_tool", json!({}))
            .await;
        assert_eq!(error(&unknown)["code"], "invalid_input");
        let worker = f.call(COMMAND, WORKER, "whoami", json!({})).await;
        assert_eq!(worker["isError"], false, "{worker}");
    }
    let none = fixture("[coordinator]\nask = []\n").await;
    none.with_orchestrator();
    let result = none
        .call(COMMAND, COORDINATOR, "close_unit", args_of("close_unit"))
        .await;
    assert_eq!(result["isError"], false, "{result}");
}

/// The answer of a session that deletes itself is there before its session ends.
#[tokio::test]
async fn a_session_that_deletes_itself_gets_scheduled_first() {
    let f = fixture("").await;
    let mut window = fake_window(&f.state);
    let body = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": {"name": "delete_session", "arguments": {}}})
    .to_string();
    let request = format!(
        "POST /command HTTP/1.1\r\nHost: x\r\nAuthorization: Bearer {}\r\nContent-Length: {}\r\n\r\n{body}",
        f.key(WORKER),
        body.len()
    );
    let mut stream = tokio::net::TcpStream::connect(f.addr).await.unwrap();
    stream.write_all(request.as_bytes()).await.unwrap();
    let id = prompt_id(&next_confirmation(&mut window).await);
    f.state.answer_confirmation(id, true);
    let mut answer = String::new();
    while !answer.contains("scheduled") {
        let mut chunk = [0u8; 4096];
        let n = within("the answer", stream.read(&mut chunk)).await.unwrap();
        assert_ne!(n, 0, "{answer}");
        answer.push_str(&String::from_utf8_lossy(&chunk[..n]));
    }
    let there = || {
        let snapshot = f.state.catalog_snapshot();
        let mut sessions = snapshot.projects.iter().flat_map(|p| &p.sessions);
        sessions.any(|s| s.id == sid(WORKER))
    };
    assert!(there(), "the session is there while the command prints");
    drop(stream);
    assert!(wait_until(Duration::from_secs(5), || !there()).await);
}
