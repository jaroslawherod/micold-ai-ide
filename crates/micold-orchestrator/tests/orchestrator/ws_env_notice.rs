//! #2175 FR-046 (review A-F1): a daemon's one-time upgrade notice reaches the owner even when the
//! orchestrator restarts before the owner sees it. The orchestrator keeps the names (never values)
//! in its registry database before it tells the daemon the notice was shown, until the owner
//! dismisses them over the client API.

use std::time::Duration;

use serde_json::{json, Value};

use crate::history::catalog;
use crate::ws_support::{fast, Api, Ws};

/// The upgrade notice of `d1` in the details, polled until it appears or `expect_none` times out.
async fn notice_of(ws: &mut Ws, first_id: u64, wait_for_it: bool) -> Vec<Value> {
    let mut found = Vec::new();
    for n in 0..100 {
        let reply = ws
            .ask(json!({"id":first_id + n,"type":"list_daemon_details"}))
            .await;
        let row = reply["rows"]
            .as_array()
            .and_then(|rows| rows.iter().find(|r| r["id"] == "d1").cloned());
        found = row
            .and_then(|r| r["env_notice"].as_array().cloned())
            .unwrap_or_default();
        if !found.is_empty() || !wait_for_it {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    found
}

#[tokio::test(flavor = "multi_thread")]
async fn a_notice_not_yet_seen_survives_an_orchestrator_restart_until_the_owner_dismisses_it() {
    let home = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let daemon = api
        .daemon_with("d1", catalog(home.path(), vec![]), |state| {
            state.init_env_notice(data.path());
        })
        .await;
    let mut ws = api.client().await;

    // The notice arrives with the orchestrator's first operation on the daemon (it is sent right
    // after the `Welcome`, ahead of the answer): here the read of its daemon-wide allowlist.
    let read = ws
        .ask(json!({"id":900,"type":"get_daemon_env_allowlist","daemon":"d1"}))
        .await;
    assert_eq!(read["type"], "daemon_env_allowlist", "{read}");
    assert_eq!(read["names"], json!([]), "{read}");
    // The names the daemon inherited and no longer passes on: names only, and never a basic.
    let names = notice_of(&mut ws, 1, true).await;
    assert!(!names.is_empty(), "the orchestrator holds the notice");
    assert!(
        names.iter().all(|n| n != "PATH" && n != "HOME"),
        "{names:?}"
    );
    // The daemon was told it was kept: it is over there (the marker is written, the file is gone).
    // `acknowledge` writes the marker, then removes the pending file: wait for both.
    for _ in 0..100 {
        if data.path().join("env-notice").exists()
            && !data.path().join("env-notice.pending").exists()
        {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(
        data.path().join("env-notice").exists(),
        "the daemon was acknowledged"
    );
    assert!(!data.path().join("env-notice.pending").exists());

    // The orchestrator restarts before the owner has seen it.
    drop(ws);
    drop(daemon);
    let dir = api.stop().await;
    let api = Api::start_tokens_in(dir, fast(), |_, _| {}).await;
    let mut ws = api.client().await;
    assert_eq!(
        notice_of(&mut ws, 1, false).await,
        names,
        "kept across the restart"
    );

    // The owner dismisses it: gone now, and after another restart.
    let dismissed = ws
        .ask(json!({"id":500,"type":"dismiss_env_notice","daemon":"d1"}))
        .await;
    assert_eq!(dismissed["type"], "ok", "{dismissed}");
    assert!(notice_of(&mut ws, 600, false).await.is_empty());
    drop(ws);
    let dir = api.stop().await;
    let api = Api::start_tokens_in(dir, fast(), |_, _| {}).await;
    let mut ws = api.client().await;
    assert!(
        notice_of(&mut ws, 1, false).await.is_empty(),
        "dismissed for good"
    );
}

/// FR-045: the daemon-wide default is read and written through the daemon's own configuration file.
#[tokio::test(flavor = "multi_thread")]
async fn the_daemon_wide_allowlist_is_saved_in_the_daemon_configuration_and_refuses_reserved_names()
{
    use std::sync::Arc;

    let home = tempfile::tempdir().unwrap();
    let file = home.path().join("daemon.toml");
    let api = Api::start().await;
    let _daemon = api
        .daemon_with("d1", catalog(home.path(), vec![]), |state| {
            std::fs::write(
                &file,
                format!(
                    "schema = 1\n# kept\n[daemon]\nname = \"t\"\nkind = \"kubernetes\"\ndata_dir = '{}'\n",
                    home.path().join("data").display()
                ),
            )
            .unwrap();
            state.set_config(Arc::new(
                micold_daemon::platform::config_watch::ConfigRuntime::open(&file).unwrap(),
            ));
        })
        .await;
    let _bare = api.daemon("d2", catalog(home.path(), vec![])).await;
    let mut ws = api.client().await;

    let empty = ws
        .ask(json!({"id":1,"type":"get_daemon_env_allowlist","daemon":"d1"}))
        .await;
    assert_eq!(
        empty,
        json!({"id":1,"type":"daemon_env_allowlist","editable":true,"names":[]})
    );
    let saved = ws
        .ask(
            json!({"id":2,"type":"set_daemon_env_allowlist","daemon":"d1",
            "names":[" B_VAR","A_VAR","B_VAR"]}),
        )
        .await;
    assert_eq!(saved["names"], json!(["A_VAR", "B_VAR"]), "{saved}");
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(
        text.contains("# kept") && text.contains("env_allowlist"),
        "{text}"
    );

    let reserved = ws
        .ask(json!({"id":3,"type":"set_daemon_env_allowlist","daemon":"d1","names":["GH_TOKEN"]}))
        .await;
    assert_eq!(reserved["code"], "env_reserved", "{reserved}");
    let malformed = ws
        .ask(json!({"id":4,"type":"set_daemon_env_allowlist","daemon":"d1","names":["1x"]}))
        .await;
    assert_eq!(malformed["code"], "env_name_invalid", "{malformed}");
    let after = ws
        .ask(json!({"id":5,"type":"get_daemon_env_allowlist","daemon":"d1"}))
        .await;
    assert_eq!(
        after["names"],
        json!(["A_VAR", "B_VAR"]),
        "nothing was lost: {after}"
    );

    // A daemon that started without a configuration file cannot change it.
    let bare = ws
        .ask(json!({"id":6,"type":"set_daemon_env_allowlist","daemon":"d2","names":["A_VAR"]}))
        .await;
    assert_eq!(bare["reason"], "not_editable", "{bare}");
}
