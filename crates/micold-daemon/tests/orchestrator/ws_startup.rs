//! #2061 M6a3 (contracts/settings-ws.md *M6a3*): a daemon's start script, as its configuration
//! resolved it, and how its last run went, read over `/api/ws` from the daemon's `config` section.

use std::sync::Arc;

use micold_core::protocol::messages::{StartupOutcome, StartupReason, StartupReport};
use micold_daemon::config_watch::ConfigRuntime;
use micold_daemon::state::DaemonState;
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
            "schema = 1\n[daemon]\nname = \"t\"\nkind = \"host\"\ndata_dir = '{}'\n\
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

    micold_daemon::startup_script::record_report(StartupReport {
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

    micold_daemon::startup_script::record_report(StartupReport {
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
