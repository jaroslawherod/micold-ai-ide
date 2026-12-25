//! #2061 M6a3 (contracts/settings-ws.md *M6a3*): a daemon's start script, as its configuration
//! resolved it, and how its last run went, read over `/api/ws` from the daemon's `config` section.

use std::sync::Arc;

use micold_core::platform::protocol::messages::{StartupOutcome, StartupReason, StartupReport};
use micold_daemon::platform::config_watch::ConfigRuntime;
use micold_daemon::platform::state::DaemonState;
use serde_json::json;

use crate::history::catalog;
use crate::ws_support::Api;

/// A configuration file with a `[startup]` table (and the script it names) in `dir`.
fn with_startup(dir: &std::path::Path, state: &DaemonState) {
    let script = dir.join("start.sh");
    std::fs::write(&script, "echo hi\n").unwrap();
    let file = dir.join("daemon.toml");
    std::fs::write(
        &file,
        format!(
            "schema = 1\n[daemon]\nname = \"t\"\nkind = \"kubernetes\"\ndata_dir = '{}'\n\
             [startup]\nscript_file = '{}'\nrun = \"once_per_container\"\non_failure = \"warn\"\n",
            dir.join("data").display(),
            script.display()
        ),
    )
    .unwrap();
    state.set_config(Arc::new(ConfigRuntime::open(&file).unwrap()));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_daemon_without_a_configuration_file_has_no_start_script() {
    let dir = tempfile::tempdir().unwrap();
    let api = Api::start().await;
    let _daemon = api.daemon("d1", catalog(dir.path(), vec![])).await;
    let mut ws = api.client().await;

    let read = ws
        .ask(json!({"id":1,"type":"get_startup","daemon":"d1"}))
        .await;
    assert_eq!(
        read,
        json!({"id":1,"type":"startup","startup":{"configured":false,
            "restart_needed":false}}),
        "{read}"
    );

    let unknown = ws
        .ask(json!({"id":2,"type":"get_startup","daemon":"nope"}))
        .await;
    assert_eq!(unknown["type"], "error", "{unknown}");
    assert_eq!(unknown["code"], "not_found", "{unknown}");
}

/// Once the link drops, the registry marks the daemon offline (not at the same instant).
#[tokio::test(flavor = "multi_thread")]
async fn an_offline_daemon_is_unreachable() {
    let dir = tempfile::tempdir().unwrap();
    let api = Api::start().await;
    let daemon = api.daemon("d1", catalog(dir.path(), vec![])).await;
    let mut ws = api.client().await;

    daemon.drop_link();
    let mut offline = serde_json::Value::Null;
    for id in 1..101 {
        offline = ws
            .ask(json!({"id":id,"type":"get_startup","daemon":"d1"}))
            .await;
        if offline["code"] == "daemon_unreachable" {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    assert_eq!(offline["code"], "daemon_unreachable", "{offline}");
}

/// One test, one process-wide report (`record_report` is a static): the policy line, the last run
/// with the output of a run that went wrong, and none of the output of one that did not.
#[tokio::test(flavor = "multi_thread")]
async fn the_policy_and_the_last_run_are_read_and_the_output_only_of_a_run_that_went_wrong() {
    let dir = tempfile::tempdir().unwrap();
    let api = Api::start().await;
    let _daemon = api
        .daemon_with("d1", catalog(dir.path(), vec![]), |state: &DaemonState| {
            with_startup(dir.path(), state);
        })
        .await;
    let mut ws = api.client().await;

    let before = ws
        .ask(json!({"id":1,"type":"get_startup","daemon":"d1"}))
        .await;
    let startup = &before["startup"];
    assert_eq!(startup["configured"], true, "{before}");
    let policy = startup["policy"].as_str().unwrap_or_default();
    assert!(
        policy.contains("run OncePerContainer") && policy.contains("on_failure Warn"),
        "{before}"
    );
    assert!(startup.get("last").is_none(), "no run yet: {before}");

    micold_daemon::platform::startup_script::record_report(StartupReport {
        outcome: StartupOutcome::Warned,
        reason: Some(StartupReason::Exit(3)),
        tail: vec!["npm ERR! 404".into(), "done".into()],
        finished_at_secs: 1_700_000_000,
    });
    let warned = ws
        .ask(json!({"id":2,"type":"get_startup","daemon":"d1"}))
        .await;
    assert_eq!(
        warned["startup"]["last"],
        json!({"outcome":"warned","reason":{"kind":"exit","detail":"3"},
            "finished_at":1_700_000_000u64,"output":["npm ERR! 404","done"]}),
        "{warned}"
    );

    micold_daemon::platform::startup_script::record_report(StartupReport {
        outcome: StartupOutcome::Ok,
        reason: None,
        tail: vec!["TOKEN=secret".into()],
        finished_at_secs: 1_700_000_100,
    });
    let ok = ws
        .ask(json!({"id":3,"type":"get_startup","daemon":"d1"}))
        .await;
    assert_eq!(
        ok["startup"]["last"],
        json!({"outcome":"ok","finished_at":1_700_000_100u64}),
        "a run that went well shows none of its output: {ok}"
    );
}

/// #2061 M6a3b (contracts/settings-ws.md *M6a3b*): the start script is read as a client edits
/// it, written inline beside the file, refused when it would not load, removed, and an unseen
/// daemon is not permitted. The script never runs on save: the restart flag says when it will.
#[tokio::test(flavor = "multi_thread")]
async fn the_start_script_is_edited_from_the_web_and_waits_for_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let api = Api::start().await;
    let _daemon = api
        .daemon_with("d1", catalog(dir.path(), vec![]), |state: &DaemonState| {
            with_startup(dir.path(), state);
        })
        .await;
    let mut ws = api.client().await;
    let script = dir.path().join("start.sh").display().to_string();

    let read = ws
        .ask(json!({"id":1,"type":"get_startup_script","daemon":"d1"}))
        .await;
    assert_eq!(
        read,
        json!({"id":1,"type":"startup_script","editable":true,"script":{
            "source":{"file":script},"shell":null,"timeout_secs":null,
            "on_failure":"warn","run":"once_per_container","export_env":true}}),
        "{read}"
    );

    let inline = json!({"source":{"inline":"echo web\n"},"shell":null,"timeout_secs":60,
        "on_failure":"refuse","run":"every_start","export_env":false});
    let saved = ws
        .ask(json!({"id":2,"type":"set_startup_script","daemon":"d1","script":inline}))
        .await;
    assert_eq!(
        saved,
        json!({"id":2,"type":"startup_script","editable":true,"script":inline}),
        "{saved}"
    );
    assert_eq!(
        std::fs::read_to_string(dir.path().join("web-startup.sh")).unwrap(),
        "echo web\n"
    );
    let status = ws
        .ask(json!({"id":3,"type":"get_startup","daemon":"d1"}))
        .await;
    assert_eq!(status["startup"]["restart_needed"], true, "{status}");

    let bad = ws
        .ask(
            json!({"id":4,"type":"set_startup_script","daemon":"d1","script":{
            "source":{"file":"rel/s.sh"},"shell":null,"timeout_secs":null,
            "on_failure":"warn","run":"every_start","export_env":true}}),
        )
        .await;
    assert_eq!(bad["code"], "refused", "{bad}");
    assert_eq!(bad["reason"], "invalid_startup", "{bad}");

    let removed = ws
        .ask(json!({"id":5,"type":"set_startup_script","daemon":"d1","script":null}))
        .await;
    assert_eq!(
        removed,
        json!({"id":5,"type":"startup_script","editable":true,"script":null}),
        "{removed}"
    );
    assert!(!dir.path().join("web-startup.sh").exists());

    let foreign = ws
        .ask(json!({"id":6,"type":"set_startup_script","daemon":"d9","script":null}))
        .await;
    assert_eq!(foreign["reason"], "not_permitted", "{foreign}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_daemon_without_a_configuration_file_cannot_take_a_start_script() {
    let dir = tempfile::tempdir().unwrap();
    let api = Api::start().await;
    let _daemon = api.daemon("d1", catalog(dir.path(), vec![])).await;
    let mut ws = api.client().await;

    let read = ws
        .ask(json!({"id":1,"type":"get_startup_script","daemon":"d1"}))
        .await;
    assert_eq!(
        read,
        json!({"id":1,"type":"startup_script","editable":false,"script":null}),
        "{read}"
    );
    let refused = ws
        .ask(json!({"id":2,"type":"set_startup_script","daemon":"d1","script":null}))
        .await;
    assert_eq!(refused["reason"], "not_editable", "{refused}");
}

/// A daemon that does not announce `startup-edit/1` (protocol 97-100 still links) is not sent the
/// request it could not decode: `unsupported`.
#[tokio::test(flavor = "multi_thread")]
async fn an_older_daemon_is_not_asked() {
    let dir = tempfile::tempdir().unwrap();
    let api = Api::start().await;
    let _daemon = api.older_daemon("d1", catalog(dir.path(), vec![])).await;
    let mut ws = api.client().await;
    for request in [
        json!({"id":1,"type":"get_startup_script","daemon":"d1"}),
        json!({"id":2,"type":"set_startup_script","daemon":"d1","script":null}),
    ] {
        let reply = ws.ask(request.clone()).await;
        assert_eq!(reply["reason"], "unsupported", "{request} -> {reply}");
    }
}
