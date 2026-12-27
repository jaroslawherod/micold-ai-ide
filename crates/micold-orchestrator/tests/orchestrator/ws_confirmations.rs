//! #2284: an agent's confirmation on a daemon reaches a signed-in client as a `confirmations`
//! message, `answer_confirmation` answers it on the daemon, and the list empties again.

use std::sync::Arc;
use std::time::Duration;

use micold_core::platform::mcp::tools::Operation;
use micold_core::platform::protocol::messages::{AdoptParent, ConfirmOperation};
use micold_core::sessions::session::SessionId;
use micold_daemon::platform::mcp::confirm::{
    Binding, CallKey, ConfirmOutcome, ConfirmRequest, ConfirmTarget,
};
use micold_daemon::platform::state::DaemonState;
use serde_json::{json, Value};
use tokio::task::JoinHandle;

use crate::history::catalog;
use crate::linked_daemon::Daemon as LinkedDaemon;
use crate::ws_support::{Api, Ws};

fn stop_request() -> ConfirmRequest {
    ConfirmRequest {
        project: "/p".into(),
        caller: SessionId::new(),
        caller_label: "planner".into(),
        operation: ConfirmOperation::StopSession,
        target: ConfirmTarget::Session(SessionId::new()),
        target_label: "reviewer".into(),
        loss: None,
        self_targeted: false,
    }
}

/// Reads messages until a `confirmations` one satisfies `want`.
async fn confirmations_where(ws: &mut Ws, want: impl Fn(&Value) -> bool) -> Value {
    loop {
        let message = ws.next().await;
        if message["type"] == "confirmations" && want(&message["items"]) {
            return message;
        }
    }
}

/// A daemon `d1` linked to an orchestrator, and a client subscribed to it.
struct Linked {
    _dir: tempfile::TempDir,
    _api: Api,
    _daemon: LinkedDaemon,
    state: Arc<DaemonState>,
    ws: Ws,
}

async fn linked() -> Linked {
    let dir = tempfile::tempdir().unwrap();
    let api = Api::start().await;
    let mut catalog = catalog(dir.path(), vec![]);
    catalog.set_daemon_id("d1".parse().unwrap());
    let state = Arc::new(DaemonState::new(catalog));
    let daemon = LinkedDaemon::link_state(&api.orchestrator, "d1", Arc::clone(&state));
    daemon.listed_online(&api.orchestrator).await;
    let mut ws = api.client().await;
    ws.ask(json!({"id":1,"type":"subscribe"})).await;
    Linked {
        _dir: dir,
        _api: api,
        _daemon: daemon,
        state,
        ws,
    }
}

/// `request`, waiting for its answer. The daemon asks a window once the orchestrator's watch is one;
/// retried until it is.
async fn asking(state: &Arc<DaemonState>, request: ConfirmRequest) -> JoinHandle<ConfirmOutcome> {
    loop {
        let (state, request) = (Arc::clone(state), request.clone());
        let asking = tokio::spawn(async move {
            let key = CallKey::of("stop_session", &Operation::StopSession { session: None });
            state.confirm(request, key, Binding::None).await
        });
        tokio::time::sleep(Duration::from_millis(200)).await;
        if !asking.is_finished() {
            return asking;
        }
    }
}

/// The one confirmation listed.
async fn the_one_listed(ws: &mut Ws) -> Value {
    let listed = confirmations_where(ws, |items| items.as_array().is_some_and(|a| a.len() == 1));
    listed.await["items"][0].clone()
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agents_confirmation_is_listed_answered_and_withdrawn() {
    let mut linked = linked().await;
    let asking = asking(&linked.state, stop_request()).await;
    let ws = &mut linked.ws;

    let item = the_one_listed(ws).await;
    assert_eq!(item["daemon"], "d1", "{item}");
    assert_eq!(item["operation"], "stop_session", "{item}");
    assert_eq!(item["requester"], "planner", "{item}");
    assert_eq!(item["target"], "reviewer", "{item}");
    assert_eq!(item["parent"], Value::Null, "{item}");

    let answered = ws
        .ask(json!({"id":2,"type":"answer_confirmation","daemon":"d1","prompt":item["id"],"allow":true}))
        .await;
    assert_eq!(answered["type"], "ok", "{answered}");
    assert_eq!(asking.await.unwrap(), ConfirmOutcome::Allowed);
    confirmations_where(ws, |items| items.as_array().is_some_and(Vec::is_empty)).await;
}

/// BUG-2600 (spec 1857 FR-018): the user reads which parent the worktree gets. The project root and a
/// worktree displayed as `default` do not look alike.
#[tokio::test(flavor = "multi_thread")]
async fn an_adoption_names_the_worktree_and_its_parent() {
    for (parent, want) in [
        (AdoptParent::ProjectRoot, json!({"kind": "project_root"})),
        (
            AdoptParent::Worktree {
                dir_name: "w".into(),
                display_name: "default".into(),
            },
            json!({"kind": "worktree", "name": "default", "dir_name": "w"}),
        ),
    ] {
        let mut linked = linked().await;
        let _asking = asking(
            &linked.state,
            ConfirmRequest {
                operation: ConfirmOperation::AdoptWorktree {
                    dir_name: "feat-x".into(),
                    parent,
                },
                target: ConfirmTarget::Worktree {
                    dir_name: "feat-x".into(),
                },
                target_label: "Feat X".into(),
                ..stop_request()
            },
        )
        .await;

        let item = the_one_listed(&mut linked.ws).await;
        assert_eq!(item["operation"], "adopt_worktree", "{item}");
        assert_eq!(item["target"], "Feat X", "{item}");
        assert_eq!(item["target_dir"], "feat-x", "{item}");
        assert_eq!(item["parent"], want, "{item}");
    }
}
