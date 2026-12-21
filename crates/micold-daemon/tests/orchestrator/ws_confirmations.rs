//! #2284: an agent's confirmation on a daemon reaches a signed-in client as a `confirmations`
//! message, `answer_confirmation` answers it on the daemon, and the list empties again.

use std::sync::Arc;
use std::time::Duration;

use micold_core::mcp::tools::Operation;
use micold_core::protocol::messages::ConfirmOperation;
use micold_core::session::SessionId;
use micold_daemon::mcp::confirm::{
    Binding, CallKey, ConfirmOutcome, ConfirmRequest, ConfirmTarget,
};
use micold_daemon::state::DaemonState;
use serde_json::{json, Value};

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

#[tokio::test(flavor = "multi_thread")]
async fn an_agents_confirmation_is_listed_answered_and_withdrawn() {
    let dir = tempfile::tempdir().unwrap();
    let api = Api::start().await;
    let mut catalog = catalog(dir.path(), vec![]);
    catalog.set_daemon_id("d1".parse().unwrap());
    let state = Arc::new(DaemonState::new(catalog));
    let daemon = LinkedDaemon::link_state(&api.orchestrator, "d1", Arc::clone(&state));
    daemon.listed_online(&api.orchestrator).await;
    let mut ws = api.client().await;
    ws.ask(json!({"id":1,"type":"subscribe"})).await;

    // The daemon asks a window once the orchestrator's watch is one; retry until it is.
    let asking = loop {
        let state = Arc::clone(&state);
        let asking = tokio::spawn(async move {
            let key = CallKey::of("stop_session", &Operation::StopSession { session: None });
            state.confirm(stop_request(), key, Binding::None).await
        });
        tokio::time::sleep(Duration::from_millis(200)).await;
        if !asking.is_finished() {
            break asking;
        }
    };

    let listed = confirmations_where(&mut ws, |items| {
        items.as_array().is_some_and(|a| a.len() == 1)
    })
    .await;
    let item = &listed["items"][0];
    assert_eq!(item["daemon"], "d1", "{listed}");
    assert_eq!(item["operation"], "stop_session", "{listed}");
    assert_eq!(item["requester"], "planner", "{listed}");
    assert_eq!(item["target"], "reviewer", "{listed}");

    let answered = ws
        .ask(json!({"id":2,"type":"answer_confirmation","daemon":"d1","prompt":item["id"],"allow":true}))
        .await;
    assert_eq!(answered["type"], "ok", "{answered}");
    assert_eq!(asking.await.unwrap(), ConfirmOutcome::Allowed);
    confirmations_where(&mut ws, |items| items.as_array().is_some_and(Vec::is_empty)).await;
}
