//! #2051 T021 (US2, research R4): a session's MCP credential relay against the orchestrator's edge
//! MCP endpoint. The grant the orchestrator mints is an ordinary `UpstreamGrant` named
//! `edge-<name>-<server>`; the relay adds its bearer, the endpoint accepts it, `Mcp-Session-Id`
//! passes through, the session sees the tools as `mcp__micold-edge-<name>-<server>__…`, and an
//! ended task's grant is refused.

#[path = "link_cert/support.rs"]
mod support;

#[path = "edge_mcp/rig.rs"]
mod rig;

use std::sync::Arc;
use std::time::Duration;

use micold_core::edge::ServerName;
use micold_core::mcp::binding::{plan_relay, BindingPlan, RelayServer};
use micold_core::provider::ToolServerSupport;
use micold_core::work_order::TaskId;
use micold_daemon::mcp_relay::{self, Relay, UpstreamHoldings};
use rig::{acme, http, rpc, EdgeRig};
use serde_json::json;

#[tokio::test(flavor = "multi_thread")]
async fn a_session_reaches_an_edge_server_through_its_relay_with_the_minted_grant() {
    let rig = EdgeRig::start().await;
    let grant = rig
        .proxy
        .mint("daemon-1", "task-1", &acme(), ServerName::Kubernetes)
        .unwrap();
    assert_eq!(grant.credential.name.as_str(), "edge-acme-kubernetes");
    assert_eq!(
        grant.credential.url.as_str(),
        format!("http://{}/v1/edge-mcp/acme/kubernetes", rig.addr)
    );

    let holdings = Arc::new(UpstreamHoldings::default());
    let task = TaskId::new("task-1");
    let entries = holdings.hold(&task, "proj", &[grant], Duration::from_secs(60));
    let (relay, listener) = Relay::bind(Arc::clone(&holdings)).await.unwrap();
    let relay = Arc::new(relay);
    tokio::spawn(mcp_relay::serve(listener, Arc::clone(&relay)));
    let url = relay.url_for(&entries[0].name);
    let (addr, path) = url
        .trim_start_matches("http://")
        .split_once('/')
        .map(|(a, p)| (a.to_owned(), format!("/{p}")))
        .unwrap();
    assert_eq!(path, "/u/edge-acme-kubernetes");
    let auth = format!("Bearer {}", entries[0].token);

    let init = http(
        &addr,
        "POST",
        &path,
        &[("Authorization", &auth)],
        &rpc(1, "initialize", json!({})),
    )
    .await;
    assert_eq!(init.status, 200, "the endpoint accepts the grant: {init:?}");
    let session = init.header("mcp-session-id").expect("an Mcp-Session-Id");
    let list = http(
        &addr,
        "POST",
        &path,
        &[("Authorization", &auth), ("Mcp-Session-Id", &session)],
        &rpc(2, "tools/list", json!({})),
    )
    .await;
    assert_eq!(list.status, 200, "{list:?}");
    assert_eq!(list.json()["result"]["tools"][0]["name"], "pods_list");

    let plan = plan_relay(
        ToolServerSupport::McpConfigArg,
        BindingPlan {
            args: Vec::new(),
            file_contents: "{}".to_owned(),
        },
        &[RelayServer {
            name: entries[0].name.as_str().to_owned(),
            url: url.clone(),
            token: entries[0].token.clone(),
        }],
        60_000,
    );
    assert!(
        plan.args
            .iter()
            .any(|a| a == "mcp__micold-edge-acme-kubernetes"),
        "{:?}",
        plan.args
    );
    assert!(plan
        .file_contents
        .contains("\"micold-edge-acme-kubernetes\""));

    rig.proxy.revoke_task("daemon-1", "task-1");
    let ended = http(
        &addr,
        "POST",
        &path,
        &[("Authorization", &auth), ("Mcp-Session-Id", &session)],
        &rpc(3, "tools/list", json!({})),
    )
    .await;
    assert_eq!(ended.status, 401, "a revoked grant is refused: {ended:?}");
}
