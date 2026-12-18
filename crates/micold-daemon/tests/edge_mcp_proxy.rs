//! #2051 T020 (US2, FR-006, SC-005): the orchestrator's edge MCP endpoint over a real edge link to
//! a fake MCP server: `tools/list` and `tools/call` cross the link, concurrent calls of two sessions
//! are not mixed, a dropped link fails a waiting call `-32001 edge "acme" is offline` within 1 s and
//! a new link serves the same session again, and the `Mcp-Session-Id` and bearer checks hold.

#[path = "link_cert/support.rs"]
mod support;

#[path = "edge_mcp/rig.rs"]
mod rig;

use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use micold_core::edge::frame::EDGE_OFFLINE_CODE;
use micold_core::edge::ServerName;
use rig::{acme, http, rpc, Answer, EdgeRig};
use serde_json::json;

const PATH: &str = "/v1/edge-mcp/acme/kubernetes";

/// A bearer granted for task `task` on `acme`'s Kubernetes server.
fn grant(rig: &EdgeRig, task: &str) -> String {
    let grant = rig
        .proxy
        .mint("daemon-1", task, &acme(), ServerName::Kubernetes)
        .unwrap();
    format!("Bearer {}", grant.value.expose())
}

async fn post(rig: &EdgeRig, auth: &str, session: Option<&str>, body: &str) -> Answer {
    let mut headers = vec![("Authorization", auth)];
    if let Some(session) = session {
        headers.push(("Mcp-Session-Id", session));
    }
    http(&rig.addr, "POST", PATH, &headers, body).await
}

/// `initialize`: the session id the endpoint issued.
async fn session(rig: &EdgeRig, auth: &str) -> String {
    let init = post(rig, auth, None, &rpc(1, "initialize", json!({}))).await;
    assert_eq!(init.status, 200, "{init:?}");
    init.header("mcp-session-id").expect("an Mcp-Session-Id")
}

async fn call_tool(
    rig: &EdgeRig,
    auth: &str,
    session: &str,
    id: u64,
    tag: &str,
    sleep_ms: u64,
) -> Answer {
    let body = rpc(
        id,
        "tools/call",
        json!({"name": "echo", "arguments": {"tag": tag, "sleep_ms": sleep_ms}}),
    );
    post(rig, auth, Some(session), &body).await
}

#[tokio::test(flavor = "multi_thread")]
async fn tools_list_and_call_cross_the_link_and_concurrent_calls_are_not_mixed() {
    let rig = EdgeRig::start().await;
    let (first, second) = (grant(&rig, "task-1"), grant(&rig, "task-2"));
    let (one, two) = (session(&rig, &first).await, session(&rig, &second).await);
    assert_ne!(one, two);

    let list = post(&rig, &first, Some(&one), &rpc(2, "tools/list", json!({}))).await;
    assert_eq!(list.status, 200, "{list:?}");
    assert_eq!(list.json()["result"]["tools"][0]["name"], "pods_list");

    let (slow, fast) = tokio::join!(
        call_tool(&rig, &first, &one, 10, "slow", 800),
        call_tool(&rig, &second, &two, 20, "fast", 0),
    );
    for (answer, id, tag) in [(slow, 10, "slow"), (fast, 20, "fast")] {
        let value = answer.json();
        assert_eq!(value["id"], id, "{value}");
        assert_eq!(value["result"]["content"][0]["text"], tag, "{value}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_dropped_link_fails_a_waiting_call_offline_and_a_new_link_serves_the_same_session() {
    let mut rig = EdgeRig::start().await;
    let auth = grant(&rig, "task-1");
    let id = session(&rig, &auth).await;
    let inits = rig.inits.load(Ordering::SeqCst);

    let waiting = {
        let (addr, auth, id) = (rig.addr.clone(), auth.clone(), id.clone());
        tokio::spawn(async move {
            let body = rpc(
                5,
                "tools/call",
                json!({"name": "echo", "arguments": {"tag": "x", "sleep_ms": 5000}}),
            );
            let reply = http(
                &addr,
                "POST",
                PATH,
                &[("Authorization", &auth), ("Mcp-Session-Id", &id)],
                &body,
            )
            .await;
            (reply, Instant::now())
        })
    };
    tokio::time::sleep(Duration::from_millis(300)).await;
    let dropped = Instant::now();
    rig.drop_link();
    let (reply, answered) = waiting.await.unwrap();
    assert!(
        answered.duration_since(dropped) < Duration::from_secs(1),
        "offline after {:?}",
        answered.duration_since(dropped)
    );
    let value = reply.json();
    assert_eq!(value["id"], 5, "{value}");
    assert_eq!(value["error"]["code"], EDGE_OFFLINE_CODE, "{value}");
    assert_eq!(value["error"]["message"], "edge \"acme\" is offline");

    rig.until_offline().await;
    let offline = post(&rig, &auth, Some(&id), &rpc(6, "tools/list", json!({}))).await;
    assert_eq!(offline.json()["error"]["code"], EDGE_OFFLINE_CODE);

    rig.relink().await;
    let again = post(&rig, &auth, Some(&id), &rpc(7, "tools/list", json!({}))).await;
    assert_eq!(again.status, 200, "{again:?}");
    assert_eq!(again.json()["result"]["tools"][0]["name"], "pods_list");
    assert_eq!(
        rig.inits.load(Ordering::SeqCst),
        inits,
        "the edge kept its MCP server session across the link drop"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn the_session_id_and_the_bearer_are_checked_and_an_ended_task_loses_its_grant() {
    let rig = EdgeRig::start().await;
    let auth = grant(&rig, "task-1");
    let list = rpc(2, "tools/list", json!({}));

    for bearer in ["", "Bearer nope"] {
        let answer = http(&rig.addr, "POST", PATH, &[("Authorization", bearer)], &list).await;
        assert_eq!(answer.status, 401, "{bearer:?}: {answer:?}");
    }
    let grafana = http(
        &rig.addr,
        "POST",
        "/v1/edge-mcp/acme/grafana",
        &[("Authorization", &auth)],
        &list,
    )
    .await;
    assert_eq!(
        grafana.status, 401,
        "a grant is for one server: {grafana:?}"
    );

    assert_eq!(post(&rig, &auth, Some("unknown"), &list).await.status, 404);
    let id = session(&rig, &auth).await;
    assert_eq!(post(&rig, &auth, Some(&id), &list).await.status, 200);
    let ended = http(
        &rig.addr,
        "DELETE",
        PATH,
        &[("Authorization", &auth), ("Mcp-Session-Id", &id)],
        "",
    )
    .await;
    assert_eq!(ended.status, 200, "{ended:?}");
    assert_eq!(post(&rig, &auth, Some(&id), &list).await.status, 404);

    rig.proxy.revoke_task("daemon-1", "task-1");
    let revoked = post(&rig, &auth, None, &rpc(1, "initialize", json!({}))).await;
    assert_eq!(revoked.status, 401, "{revoked:?}");
    assert_eq!(rig.proxy.grant_count(), 0);
}
