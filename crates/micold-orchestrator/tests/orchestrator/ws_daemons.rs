//! #2061 M5g3a: over `/api/ws` a signed-in client lists each daemon with what the registry holds of
//! it, forgets an offline daemon (an online one is refused), and resets a daemon's link so it dials
//! again.

use std::time::Duration;

use micold_core::platform::protocol::keepalive::LIVENESS_DEADLINE;
use serde_json::json;

use crate::history::catalog;
use crate::support::{announcement, record_when, FakeDaemon};
use crate::ws_support::Api;

#[tokio::test(flavor = "multi_thread")]
async fn details_list_kind_version_and_capabilities_and_an_online_daemon_is_not_forgotten() {
    let home = tempfile::tempdir().unwrap();
    let api = Api::start().await;
    let _daemon = api.daemon("d1", catalog(home.path(), vec![])).await;
    let mut ws = api.client().await;

    let details = ws.ask(json!({"id":1,"type":"list_daemon_details"})).await;
    assert_eq!(details["type"], "daemon_details", "{details}");
    let [row] = &details["rows"].as_array().unwrap()[..] else {
        panic!("one daemon: {details}")
    };
    assert_eq!(row["id"], "d1");
    assert_eq!(row["status"], "online");
    assert_eq!(row["kind"], "kubernetes");
    assert!(row["protocol_version"].as_u64().unwrap() > 0);
    assert!(row["last_seen"].as_u64().unwrap() > 0);
    assert!(row["capabilities"].is_array());

    let online = ws
        .ask(json!({"id":2,"type":"forget_daemon","daemon":"d1"}))
        .await;
    assert_eq!(online["reason"], "daemon_online", "{online}");
    let unknown = ws
        .ask(json!({"id":3,"type":"forget_daemon","daemon":"d9"}))
        .await;
    assert_eq!(unknown["reason"], "not_permitted", "{unknown}");
    let still = ws.ask(json!({"id":4,"type":"list_daemon_details"})).await;
    assert_eq!(still["rows"].as_array().unwrap().len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn reconnect_ends_the_link_and_the_daemon_dials_again() {
    let home = tempfile::tempdir().unwrap();
    let api = Api::start().await;
    let daemon = api.daemon("d1", catalog(home.path(), vec![])).await;
    let mut ws = api.client().await;

    let reply = ws
        .ask(json!({"id":1,"type":"reconnect_daemon","daemon":"d1"}))
        .await;
    assert_eq!(reply["type"], "ok", "{reply}");
    record_when(&api.orchestrator, "d1", |r| r["health"] == "offline").await;
    daemon.listed_online(&api.orchestrator).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_offline_daemon_is_forgotten_and_leaves_the_list() {
    let api = Api::start().await;
    // The daemon's transport ends, so its link is unhooked; once silent it is listed offline.
    drop(FakeDaemon::link(&api.orchestrator, &announcement("a")).await);
    api.orchestrator
        .clock
        .advance(LIVENESS_DEADLINE + Duration::from_secs(1));
    record_when(&api.orchestrator, "a", |r| r["health"] == "offline").await;
    let mut ws = api.client().await;

    let reconnect = ws
        .ask(json!({"id":1,"type":"reconnect_daemon","daemon":"a"}))
        .await;
    assert_eq!(
        reconnect["type"], "ok",
        "an offline daemon has nothing to reset: {reconnect}"
    );
    let forgotten = ws
        .ask(json!({"id":2,"type":"forget_daemon","daemon":"a"}))
        .await;
    assert_eq!(forgotten["type"], "ok", "{forgotten}");
    let details = ws.ask(json!({"id":3,"type":"list_daemon_details"})).await;
    assert!(details["rows"].as_array().unwrap().is_empty(), "{details}");
    let daemons = ws.ask(json!({"id":4,"type":"list_daemons"})).await;
    assert!(daemons["rows"].as_array().unwrap().is_empty(), "{daemons}");
    let again = ws
        .ask(json!({"id":5,"type":"forget_daemon","daemon":"a"}))
        .await;
    assert_eq!(again["reason"], "not_permitted", "{again}");
}
