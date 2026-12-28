//! A session that runs by the flow of its task (#3060, FR-015): what the daemon answers the orchestrator
//! that hands the flow and starts the session, and that it starts none without the flow it names. The
//! launch itself is tested beside the code, and a whole worker in the orchestrator's `flow_worker.rs`.
// unix-only: the stand-in CLI of support/structured.rs is a POSIX shell script on PATH.
#![cfg(unix)]

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use futures_util::SinkExt;
use micold_core::coordination::task_flow::digest;
use micold_core::coordination::work_order::TaskId;
use micold_core::platform::protocol::codec::Frame;
use micold_core::platform::protocol::messages::{
    ClientMsg, DaemonMsg, OperationResult, TaskFlowRef,
};
use micold_core::sessions::session::{AiCli, PermissionMode, SessionId, SessionKind};
use micold_daemon::coordination::task_flows::StoredFlows;
use micold_daemon::sessions::hooks::HookReceiver;

#[path = "support/conn.rs"]
mod conn;
#[path = "support/history.rs"]
mod history;
#[path = "support/mcp.rs"]
mod mcp;
#[path = "support/structured.rs"]
mod structured;
use conn::{answer, connect_link, Client};
use history::service;
use structured::{fake_stream_cli, record, starts, stream_script};

/// A text of the example that the flow framework keeps for later releases.
fn example(name: &str) -> String {
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../flow/tests/bundles");
    std::fs::read_to_string(examples.join(name)).unwrap()
}

async fn asks(
    client: &mut Client,
    request: ClientMsg,
    req: u64,
) -> Result<OperationResult, String> {
    client.send(Frame::Control(request)).await.expect("sent");
    match answer(client, req).await {
        DaemonMsg::OperationOk { result, .. } => Ok(result),
        DaemonMsg::OperationError { message, .. } => Err(message),
        other => unreachable!("{other:?}"),
    }
}

fn create(req: u64, project: &Path, flow: Option<TaskFlowRef>) -> ClientMsg {
    ClientMsg::SessionCreate {
        req,
        project: project.to_path_buf(),
        worktree_dir: String::new(),
        provider: AiCli::ClaudeCode,
        allow_additional_session: true,
        kind: SessionKind::Structured,
        permission_mode: PermissionMode::default(),
        first_prompt: None,
        model: Default::default(),
        effort: Default::default(),
        flow,
    }
}

fn put(req: u64, flow: &TaskFlowRef, bundle: &str, context: &str) -> ClientMsg {
    ClientMsg::PutTaskFlow {
        req,
        task: flow.task.clone(),
        digest: flow.digest.clone(),
        bundle: bundle.to_owned(),
        context: context.to_owned(),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_session_starts_on_the_flow_it_names_or_not_at_all() {
    fake_stream_cli();
    let (data, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let dir = project.path();
    stream_script(dir, "");
    let state = service(dir, vec![]);
    let (bundle, context) = (example("1/bundle.json"), example("1/context.json"));
    let flow = TaskFlowRef {
        task: TaskId::new("t-1"),
        digest: digest(&bundle, &context),
    };
    let (hooks, _listener) = HookReceiver::bind(data.path().join("hooks")).await.unwrap();
    state.set_hooks(hooks);
    let mut client = connect_link(&state).await;
    let refused = asks(&mut client, put(1, &flow, &bundle, &context), 1).await;
    assert_eq!(refused.unwrap_err(), "this daemon keeps no flows of tasks");

    state.set_task_flows(Arc::new(StoredFlows::installed(data.path())));
    let refused = asks(&mut client, create(2, dir, Some(flow.clone())), 2).await;
    let missing = "this daemon does not have the flow of the session's task";
    assert_eq!(refused.unwrap_err(), missing);
    let provision = ClientMsg::WorkspaceProvision {
        req: 3,
        unit: "u-1".to_owned(),
        name: "one".to_owned(),
        provider: AiCli::ClaudeCode,
        first_prompt: String::new(),
        worktrees: vec![("shop".to_owned(), dir.to_string_lossy().into_owned())],
        harness: "shop".to_owned(),
        access: None,
        model: Default::default(),
        effort: Default::default(),
        flow: Some(flow.clone()),
    };
    let refused = asks(&mut client, provision, 3).await;
    assert_eq!(refused.unwrap_err(), missing);
    let changed = context.replace("t-1", "t-2");
    let refused = asks(&mut client, put(4, &flow, &bundle, &changed), 4).await;
    assert_eq!(
        refused.unwrap_err(),
        "the flow is not the one its digest names"
    );
    let refused = asks(&mut client, create(5, dir, Some(flow.clone())), 5).await;
    assert_eq!(refused.unwrap_err(), missing);
    assert!(state.sessions_for(dir).is_empty() && starts(dir) == 0);

    let stored = asks(&mut client, put(6, &flow, &bundle, &context), 6).await;
    let TaskFlowRef { task, digest } = flow.clone();
    assert_eq!(stored, Ok(OperationResult::TaskFlowStored { task, digest }));
    let made = asks(&mut client, create(7, dir, Some(flow.clone())), 7).await;
    let Ok(OperationResult::SessionCreated { session }) = made else {
        panic!("not created: {made:?}")
    };
    let argv = record(dir, "argv-record");
    assert!(argv.contains(&flow.digest), "{argv}");
    // The settings of the branch cannot name another flow: this file wins over them.
    let mut args = argv.lines();
    args.find(|arg| *arg == "--settings");
    let settings = std::fs::read_to_string(args.next().unwrap()).unwrap();
    let settings: serde_json::Value = serde_json::from_str(&settings).unwrap();
    let env = record(dir, "env-record");
    let of_flow = env.lines().filter_map(|line| line.split_once('='));
    let of_flow: Vec<_> = of_flow
        .filter(|(name, _)| name.starts_with("MICOLD_FLOW_"))
        .collect();
    assert_eq!(of_flow.len(), 5, "{env}");
    for (name, value) in of_flow {
        assert_eq!(settings["env"][name], value, "{name}");
    }
    let limit = settings["env"]["BASH_MAX_TIMEOUT_MS"].as_str().unwrap();
    assert!(limit.parse::<u64>().unwrap() >= 600_000, "{limit}");
    let listed = |id: SessionId| {
        let all = state.catalog_snapshot().projects.into_iter();
        let mut all = all.flat_map(|p| p.sessions);
        all.find(|s| s.id == id).unwrap()
    };
    assert_eq!(listed(session).flow_missing, None);

    // Another daemon on the same record, without the flow: it says so, and starts nothing.
    let elsewhere = tempfile::tempdir().unwrap();
    state.stop_session(session);
    state.set_task_flows(Arc::new(StoredFlows::installed(elsewhere.path())));
    assert_eq!(listed(session).flow_missing, Some(Box::new(flow.clone())));
    let ran = starts(dir);
    let start = ClientMsg::SessionStart {
        session,
        allow_additional_session: true,
    };
    client.send(Frame::Control(start)).await.expect("sent");
    let failed = async {
        while !format!("{:?}", listed(session).lifecycle).contains("does not have the flow") {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    let failed = tokio::time::timeout(Duration::from_secs(10), failed).await;
    failed.expect("the start is refused");
    let stored = asks(&mut client, put(8, &flow, &bundle, &context), 8).await;
    assert!(stored.is_ok(), "{stored:?}");
    assert_eq!((starts(dir), listed(session).flow_missing), (ran, None));
}
