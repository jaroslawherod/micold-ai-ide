//! #2061 M5c (contracts/settings-ws.md): a daemon's settings read and changed over `/api/ws`,
//! relayed by the orchestrator to the daemon's own `Welcome` and `SettingsSet`.

use micold_daemon::state::DaemonState;
use serde_json::json;

use crate::history::catalog;
use crate::ws_support::Api;

#[tokio::test(flavor = "multi_thread")]
async fn settings_are_read_and_only_the_named_ones_changed() {
    let dir = tempfile::tempdir().unwrap();
    let api = Api::start().await;
    let _daemon = api
        .daemon_with("d1", catalog(dir.path(), vec![]), |state: &DaemonState| {
            state.set_pr_status_enabled(false).unwrap();
            state.set_jira_enabled(true).unwrap();
        })
        .await;
    let mut ws = api.client().await;

    let read = ws
        .ask(json!({"id":1,"type":"get_settings","daemon":"d1"}))
        .await;
    assert_eq!(read["type"], "settings", "{read}");
    let before = read["settings"].clone();
    assert_eq!(before["pull_requests"], false, "{read}");
    assert_eq!(before["jira"], true, "{read}");
    assert!(before["default_provider"].is_string(), "{read}");

    let changed = ws
        .ask(
            json!({"id":2,"type":"update_settings","daemon":"d1","pull_requests":true,
            "jira":false}),
        )
        .await;
    assert_eq!(changed["type"], "settings", "{changed}");
    let mut want = before.clone();
    want["pull_requests"] = json!(true);
    want["jira"] = json!(false);
    assert_eq!(changed["settings"], want, "{changed}");

    let mut other = api.client().await;
    let again = other
        .ask(json!({"id":3,"type":"get_settings","daemon":"d1"}))
        .await;
    assert_eq!(again["settings"], want, "{again}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_foreign_or_unknown_daemon_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let api = Api::start().await;
    let _daemon = api.daemon("d1", catalog(dir.path(), vec![])).await;
    let mut ws = api.client().await;

    let foreign = ws
        .ask(json!({"id":1,"type":"update_settings","daemon":"d9","jira":true}))
        .await;
    assert_eq!(foreign["reason"], "not_permitted", "{foreign}");
    let kept = ws
        .ask(json!({"id":3,"type":"get_settings","daemon":"d1"}))
        .await;
    assert_eq!(kept["settings"]["jira"], false, "{kept}");
    let unknown = ws
        .ask(json!({"id":2,"type":"get_settings","daemon":"d9"}))
        .await;
    assert_eq!(unknown["type"], "error", "{unknown}");
    assert_eq!(unknown["code"], "not_found", "{unknown}");
}
