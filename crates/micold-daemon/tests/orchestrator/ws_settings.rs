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
    let label_mapping = ws
        .ask(json!({"id":4,"type":"get_label_mapping","daemon":"d9"}))
        .await;
    assert_eq!(label_mapping["code"], "not_found", "{label_mapping}");
}

/// #2061 M5c2: d1 with its Jira token files in `tokens`, and a client.
async fn with_token_dir(
    dir: &std::path::Path,
    tokens: &std::path::Path,
) -> (Api, crate::linked_daemon::Daemon) {
    let api = Api::start().await;
    let tokens = tokens.to_owned();
    let daemon = api
        .daemon_with("d1", catalog(dir, vec![]), move |state: &DaemonState| {
            let source = std::sync::Arc::new(micold_core::jira::FakeJiraSource::new());
            state.set_jira_reads(source, tokens);
        })
        .await;
    (api, daemon)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_jira_token_is_stored_on_the_daemons_machine_and_never_sent_back() {
    const TOKEN: &str = "ATATT3x-s3cret";
    let dir = tempfile::tempdir().unwrap();
    let tokens = tempfile::tempdir().unwrap();
    let (api, _daemon) = with_token_dir(dir.path(), tokens.path()).await;
    let mut ws = api.client().await;
    let (project, _root) = crate::ws_session_control::project_and_root(&mut ws).await;
    let file = micold_core::store::jira_token_path(tokens.path(), dir.path());

    let none = ws
        .ask(json!({"id":1,"type":"get_jira_token","daemon":"d1","project":project}))
        .await;
    assert_eq!(none, json!({"id":1,"type":"jira_token","saved":false}));

    let saved = ws
        .ask(
            json!({"id":2,"type":"set_jira_token","daemon":"d1","project":project,
            "token":format!(" {TOKEN}\n")}),
        )
        .await;
    assert_eq!(saved, json!({"id":2,"type":"jira_token","saved":true}));
    assert_eq!(std::fs::read_to_string(&file).unwrap().trim(), TOKEN);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&file).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600, "token file mode {mode:#o}");
    }
    let mut other = api.client().await;
    let read = other
        .ask(json!({"id":3,"type":"get_jira_token","daemon":"d1","project":project}))
        .await;
    assert_eq!(read, json!({"id":3,"type":"jira_token","saved":true}));

    let blank = ws
        .ask(
            json!({"id":4,"type":"set_jira_token","daemon":"d1","project":project,
            "token":"  "}),
        )
        .await;
    assert_eq!(blank["reason"], "invalid_token", "{blank}");
    assert_eq!(std::fs::read_to_string(&file).unwrap().trim(), TOKEN);

    let foreign = ws
        .ask(
            json!({"id":5,"type":"set_jira_token","daemon":"d9","project":project,
            "token":"other"}),
        )
        .await;
    assert_eq!(foreign["reason"], "not_permitted", "{foreign}");
    assert_eq!(std::fs::read_to_string(&file).unwrap().trim(), TOKEN);

    let removed = ws
        .ask(
            json!({"id":6,"type":"set_jira_token","daemon":"d1","project":project,
            "token":null}),
        )
        .await;
    assert_eq!(removed, json!({"id":6,"type":"jira_token","saved":false}));
    assert!(!file.exists());

    for (id, message) in [
        (
            7,
            json!({"type":"get_jira_token","daemon":"d1","project":"d1:nope"}),
        ),
        (
            8,
            json!({"type":"set_jira_token","daemon":"d1","project":"d1:nope","token":"x"}),
        ),
        (
            9,
            json!({"type":"get_jira_token","daemon":"d9","project":project}),
        ),
    ] {
        let mut message = message;
        message["id"] = json!(id);
        let reply = ws.ask(message).await;
        assert_eq!(reply["type"], "error", "{reply}");
        assert_eq!(reply["code"], "not_found", "{reply}");
    }
    for reply in [none, saved, read, blank, foreign, removed] {
        assert!(!reply.to_string().contains(TOKEN), "{reply}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_label_mapping_is_read_and_saved() {
    let dir = tempfile::tempdir().unwrap();
    let api = Api::start().await;
    let _daemon = api.daemon("d1", catalog(dir.path(), vec![])).await;
    let mut ws = api.client().await;

    let default = ws
        .ask(json!({"id":1,"type":"get_label_mapping","daemon":"d1"}))
        .await;
    assert_eq!(
        default["entries"],
        serde_json::to_value(micold_core::issue_types::default_mapping()).unwrap(),
        "{default}"
    );

    let entries = json!([{"label":"bug","type":"fix"},{"label":"feature","type":"feat"}]);
    let padded = json!([{"label":" bug ","type":"fix"},{"label":"feature","type":"feat"}]);
    let saved = ws
        .ask(json!({"id":2,"type":"set_label_mapping","daemon":"d1","entries":padded}))
        .await;
    assert_eq!(
        saved,
        json!({"id":2,"type":"label_mapping","entries":entries})
    );
    let mut other = api.client().await;
    let read = other
        .ask(json!({"id":3,"type":"get_label_mapping","daemon":"d1"}))
        .await;
    assert_eq!(read["entries"], entries, "{read}");

    for (id, bad) in [
        (4, json!([{"label":" ","type":"fix"}])),
        (
            5,
            json!([{"label":"bug","type":"fix"},{"label":"BUG","type":"feat"}]),
        ),
    ] {
        let refused = ws
            .ask(json!({"id":id,"type":"set_label_mapping","daemon":"d1","entries":bad}))
            .await;
        assert_eq!(refused["reason"], "invalid_mapping", "{refused}");
    }
    let foreign = ws
        .ask(json!({"id":6,"type":"set_label_mapping","daemon":"d9","entries":[]}))
        .await;
    assert_eq!(foreign["reason"], "not_permitted", "{foreign}");
    let kept = ws
        .ask(json!({"id":7,"type":"get_label_mapping","daemon":"d1"}))
        .await;
    assert_eq!(kept["entries"], entries, "{kept}");
}
