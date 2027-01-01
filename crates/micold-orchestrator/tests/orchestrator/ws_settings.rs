//! #2061 M5c (contracts/settings-ws.md): a daemon's settings read and changed over `/api/ws`,
//! relayed by the orchestrator to the daemon's own `Welcome` and `SettingsSet`.

use micold_daemon::platform::state::DaemonState;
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

/// #2999 (FR-001): no Notifications switch is reported, and a page of an earlier version that sends
/// one changes nothing and is answered with the settings.
#[tokio::test(flavor = "multi_thread")]
async fn an_old_pages_notifications_switch_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let api = Api::start().await;
    let _daemon = api.daemon("d1", catalog(dir.path(), vec![])).await;
    let mut ws = api.client().await;
    let read = ws
        .ask(json!({"id":1,"type":"get_settings","daemon":"d1"}))
        .await;
    assert_eq!(read["type"], "settings", "{read}");
    assert!(read["settings"].get("notifications").is_none(), "{read}");
    let asked = ws
        .ask(json!({"id":2,"type":"update_settings","daemon":"d1","notifications":false}))
        .await;
    assert_eq!(asked["type"], "settings", "{asked}");
    assert_eq!(asked["settings"], read["settings"], "{asked}");
}

/// #2061 M6c (T238): the default prompt template is read, saved as written and kept apart from the
/// switches.
#[tokio::test(flavor = "multi_thread")]
async fn the_default_prompt_template_is_read_and_saved() {
    let dir = tempfile::tempdir().unwrap();
    let api = Api::start().await;
    let _daemon = api.daemon("d1", catalog(dir.path(), vec![])).await;
    let mut ws = api.client().await;

    let read = ws
        .ask(json!({"id":1,"type":"get_settings","daemon":"d1"}))
        .await;
    assert_eq!(read["settings"]["default_prompt_template"], "", "{read}");

    let template = "Fix {issue}: {issue_title}\n{issue_body}";
    let saved = ws
        .ask(json!({"id":2,"type":"update_settings","daemon":"d1",
            "default_prompt_template":template}))
        .await;
    assert_eq!(
        saved["settings"]["default_prompt_template"], template,
        "{saved}"
    );
    assert_eq!(saved["settings"]["jira"], false, "{saved}");

    let cleared = ws
        .ask(json!({"id":3,"type":"update_settings","daemon":"d1","jira":true}))
        .await;
    assert_eq!(
        cleared["settings"]["default_prompt_template"], template,
        "an unnamed change leaves it: {cleared}"
    );
    let emptied = ws
        .ask(json!({"id":4,"type":"update_settings","daemon":"d1","default_prompt_template":""}))
        .await;
    assert_eq!(
        emptied["settings"]["default_prompt_template"], "",
        "{emptied}"
    );
}

/// #2061 (late review of M6c1; feature 1161 FR-005): a template with an unknown placeholder or an
/// unbalanced brace is refused on save, with its own reason, and the stored one does not change.
#[tokio::test(flavor = "multi_thread")]
async fn a_template_that_does_not_parse_is_refused_and_not_stored() {
    let dir = tempfile::tempdir().unwrap();
    let api = Api::start().await;
    let _daemon = api.daemon("d1", catalog(dir.path(), vec![])).await;
    let mut ws = api.client().await;
    let kept = "Fix {issue} {{literal}}";
    let saved = ws
        .ask(json!({"id":1,"type":"update_settings","daemon":"d1","default_prompt_template":kept}))
        .await;
    assert_eq!(
        saved["settings"]["default_prompt_template"], kept,
        "{saved}"
    );

    for (id, bad, reason) in [
        (2, "Fix {issu}", "unknown_placeholder"),
        (3, "Fix {issue", "unbalanced_brace"),
        (4, "Fix issue}", "unbalanced_brace"),
    ] {
        let refused = ws
            .ask(json!({"id":id,"type":"update_settings","daemon":"d1",
                "default_prompt_template":bad}))
            .await;
        assert_eq!(refused["type"], "error", "{bad}: {refused}");
        assert_eq!(refused["code"], "refused", "{bad}: {refused}");
        assert_eq!(refused["reason"], reason, "{bad}: {refused}");
    }
    let read = ws
        .ask(json!({"id":5,"type":"get_settings","daemon":"d1"}))
        .await;
    assert_eq!(read["settings"]["default_prompt_template"], kept, "{read}");
}

/// #2061 T201 (M6a1): the environment-include settings are read, changed in one save, and the
/// daemon's clamp on the timeout shows in the answer; a second client reads the same.
#[tokio::test(flavor = "multi_thread")]
async fn the_environment_include_settings_are_read_and_saved() {
    let dir = tempfile::tempdir().unwrap();
    let api = Api::start().await;
    let _daemon = api.daemon("d1", catalog(dir.path(), vec![])).await;
    let mut ws = api.client().await;

    let read = ws
        .ask(json!({"id":1,"type":"get_settings","daemon":"d1"}))
        .await;
    let before = read["settings"].clone();
    assert_eq!(before["env_include_enabled"], true, "{read}");
    assert!(before["env_include_script_path"].is_string(), "{read}");
    assert!(before["env_include_timeout_secs"].is_u64(), "{read}");

    let changed = ws
        .ask(
            json!({"id":2,"type":"update_settings","daemon":"d1","env_include_enabled":false,
            "env_include_script_path":"/home/u/.profile","env_include_timeout_secs":20}),
        )
        .await;
    assert_eq!(changed["type"], "settings", "{changed}");
    let settings = &changed["settings"];
    assert_eq!(settings["env_include_enabled"], false, "{changed}");
    assert_eq!(
        settings["env_include_script_path"], "/home/u/.profile",
        "{changed}"
    );
    assert_eq!(settings["env_include_timeout_secs"], 20, "{changed}");
    assert_eq!(
        settings["pull_requests"], before["pull_requests"],
        "{changed}"
    );

    // A value outside the daemon's range is kept as the daemon clamps it.
    let clamped = ws
        .ask(json!({"id":3,"type":"update_settings","daemon":"d1","env_include_timeout_secs":0}))
        .await;
    let kept = clamped["settings"]["env_include_timeout_secs"]
        .as_u64()
        .unwrap();
    assert!(kept >= 1, "{clamped}");

    let mut other = api.client().await;
    let again = other
        .ask(json!({"id":4,"type":"get_settings","daemon":"d1"}))
        .await;
    assert_eq!(again["settings"], clamped["settings"], "{again}");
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
            let source = std::sync::Arc::new(micold_core::trackers::jira::FakeJiraSource::new());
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
    let file = micold_core::workspaces::store::jira_token_path(tokens.path(), dir.path());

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
        serde_json::to_value(micold_core::trackers::issue_types::default_mapping()).unwrap(),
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

/// #2061 M5d2: d1 keeping its GitHub token and opt-in in `github`, and a client.
async fn with_github_dir(
    dir: &std::path::Path,
    github: &std::path::Path,
) -> (Api, crate::linked_daemon::Daemon) {
    let api = Api::start().await;
    let github = github.to_owned();
    // #2126 M6 (FR-013, FR-025): the per-daemon token is kept only for a daemon that cannot take
    // a hand-over.
    let daemon = api
        .older_daemon_with("d1", catalog(dir, vec![]), move |state: &DaemonState| {
            state.set_github_tokens_dir(github);
        })
        .await;
    (api, daemon)
}

/// #2126 M6 (FR-013, US4-3): for a daemon that takes work orders the per-daemon requests are
/// refused, naming the orchestrator's GitHub tokens section, and change nothing.
#[tokio::test(flavor = "multi_thread")]
async fn a_daemon_taking_work_orders_refuses_the_per_daemon_github_token() {
    let dir = tempfile::tempdir().unwrap();
    let github_root = tempfile::tempdir().unwrap();
    let github = github_root.path().join("github");
    let api = Api::start_with_tokens(crate::ws_support::fast(), |_, _| {}).await;
    let kept = github.clone();
    let _daemon = api
        .daemon_with(
            "d1",
            catalog(dir.path(), vec![]),
            move |state: &DaemonState| {
                state.set_github_tokens_dir(kept);
            },
        )
        .await;
    let mut ws = api.client().await;
    for ask in [
        json!({"id":1,"type":"get_github_tokens","daemon":"d1"}),
        json!({"id":2,"type":"set_github_token","daemon":"d1","token":"github_pat_x"}),
        json!({"id":3,"type":"set_github_tokens","daemon":"d1","enabled":true}),
    ] {
        let refused = ws.ask(ask).await;
        assert_eq!(refused["code"], "refused", "{refused}");
        assert_eq!(refused["reason"], "github_tokens_moved", "{refused}");
    }
    assert!(!micold_core::trackers::github_tokens::token_path(&github).exists());
    assert!(!micold_core::trackers::github_tokens::is_enabled(&github));
}

/// #2126 M6 review A F5, F6: the per-daemon token stays where the orchestrator cannot hand one
/// over: an orchestrator with no token store, or a daemon that takes work orders but holds no
/// task token (one without task sockets, such as a Windows build).
#[tokio::test(flavor = "multi_thread")]
async fn the_per_daemon_github_token_stays_where_no_hand_over_can_replace_it() {
    for store in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let github_root = tempfile::tempdir().unwrap();
        let kept = github_root.path().join("github");
        let api = if store {
            Api::start_with_tokens(crate::ws_support::fast(), |_, _| {}).await
        } else {
            Api::start().await
        };
        let setup = move |state: &DaemonState| state.set_github_tokens_dir(kept);
        let mut held = catalog(dir.path(), vec![]);
        held.set_daemon_id("d1".parse().unwrap());
        let state = std::sync::Arc::new(DaemonState::new(held));
        setup(&state);
        let daemon =
            crate::linked_daemon::Daemon::link_announcing(&api.orchestrator, "d1", state, |a| {
                if store {
                    a.capabilities
                        .remove(micold_core::coordination::work_order::CAP_TASK_TOKEN);
                }
            });
        daemon.listed_online(&api.orchestrator).await;
        let mut ws = api.client().await;
        let set = ws
            .ask(json!({"id":2,"type":"set_github_token","daemon":"d1","token":"github_pat_x"}))
            .await;
        assert_eq!(set["type"], "github_tokens", "store {store}: {set}");
        assert_eq!(set["saved"], true, "store {store}: {set}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_github_token_is_stored_on_the_daemons_machine_and_never_sent_back() {
    const TOKEN: &str = "github_pat_11AAAA-s3cret";
    let dir = tempfile::tempdir().unwrap();
    let github_root = tempfile::tempdir().unwrap();
    let github = github_root.path().join("github");
    let (api, _daemon) = with_github_dir(dir.path(), &github).await;
    let mut ws = api.client().await;
    let file = micold_core::trackers::github_tokens::token_path(&github);

    let none = ws
        .ask(json!({"id":1,"type":"get_github_tokens","daemon":"d1"}))
        .await;
    assert_eq!(
        none,
        json!({"id":1,"type":"github_tokens","enabled":false,"saved":false})
    );

    let saved = ws
        .ask(json!({"id":2,"type":"set_github_token","daemon":"d1","token":format!(" {TOKEN}\n")}))
        .await;
    assert_eq!(
        saved,
        json!({"id":2,"type":"github_tokens","enabled":false,"saved":true})
    );
    assert_eq!(std::fs::read_to_string(&file).unwrap().trim(), TOKEN);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&file).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600, "token file mode {mode:#o}");
    }

    let enabled = ws
        .ask(json!({"id":3,"type":"set_github_tokens","daemon":"d1","enabled":true}))
        .await;
    assert_eq!(
        enabled,
        json!({"id":3,"type":"github_tokens","enabled":true,"saved":true})
    );
    let mut other = api.client().await;
    let read = other
        .ask(json!({"id":4,"type":"get_github_tokens","daemon":"d1"}))
        .await;
    assert_eq!(
        read,
        json!({"id":4,"type":"github_tokens","enabled":true,"saved":true})
    );

    for (id, token) in [(5, "  "), (6, "two words")] {
        let refused = ws
            .ask(json!({"id":id,"type":"set_github_token","daemon":"d1","token":token}))
            .await;
        assert_eq!(refused["reason"], "invalid_token", "{refused}");
        assert_eq!(std::fs::read_to_string(&file).unwrap().trim(), TOKEN);
    }

    let foreign = ws
        .ask(json!({"id":7,"type":"set_github_token","daemon":"d9","token":"other"}))
        .await;
    assert_eq!(foreign["reason"], "not_permitted", "{foreign}");
    let foreign_switch = ws
        .ask(json!({"id":8,"type":"set_github_tokens","daemon":"d9","enabled":false}))
        .await;
    assert_eq!(
        foreign_switch["reason"], "not_permitted",
        "{foreign_switch}"
    );
    assert_eq!(std::fs::read_to_string(&file).unwrap().trim(), TOKEN);
    assert!(micold_core::trackers::github_tokens::is_enabled(&github));

    let unknown = ws
        .ask(json!({"id":9,"type":"get_github_tokens","daemon":"d9"}))
        .await;
    assert_eq!(unknown["code"], "not_found", "{unknown}");

    let off = ws
        .ask(json!({"id":10,"type":"set_github_tokens","daemon":"d1","enabled":false}))
        .await;
    assert_eq!(
        off,
        json!({"id":10,"type":"github_tokens","enabled":false,"saved":true})
    );
    let removed = ws
        .ask(json!({"id":11,"type":"set_github_token","daemon":"d1","token":null}))
        .await;
    assert_eq!(
        removed,
        json!({"id":11,"type":"github_tokens","enabled":false,"saved":false})
    );
    assert!(!file.exists());

    for reply in [
        none,
        saved,
        enabled,
        read,
        foreign,
        foreign_switch,
        off,
        removed,
    ] {
        assert!(!reply.to_string().contains(TOKEN), "{reply}");
    }
}

/// A `tracing` writer that keeps what is logged.
#[derive(Clone, Default)]
pub(crate) struct LogBuffer(pub(crate) std::sync::Arc<std::sync::Mutex<Vec<u8>>>);

impl std::io::Write for LogBuffer {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for LogBuffer {
    type Writer = LogBuffer;
    fn make_writer(&'a self) -> Self::Writer {
        self.clone()
    }
}

/// #2061 M5d2: a GitHub token is in no log line and no refusal, even when the write fails.
#[test]
fn a_github_token_is_never_logged_or_put_in_a_refusal() {
    const TOKEN: &str = "github_pat_11BBBB-l0gme-not";
    let log = LogBuffer::default();
    let subscriber = tracing_subscriber::fmt()
        .with_writer(log.clone())
        .with_ansi(false)
        .with_max_level(tracing::Level::TRACE)
        .finish();
    let tmp = tempfile::tempdir().unwrap();
    let state = DaemonState::new(micold_daemon::platform::catalog::Catalog::ephemeral());
    // A file where the directory should be: every write fails.
    let blocked = tmp.path().join("blocked");
    std::fs::write(&blocked, "x").unwrap();
    state.set_github_tokens_dir(blocked.join("github"));

    let mut refusals = Vec::new();
    crate::history::log_capture::with_default(subscriber, || {
        refusals.push(state.set_github_token(Some(TOKEN)));
        refusals.push(state.set_github_token(Some(&format!("{TOKEN} {TOKEN}"))));
        refusals.push(state.set_github_tokens_enabled(true));
    });
    let io_failed = refusals[0].as_ref().unwrap_err();
    assert_eq!(io_failed.0, "io_failed");
    assert_eq!(refusals[1].as_ref().unwrap_err().0, "invalid_token");
    assert_eq!(refusals[2].as_ref().unwrap_err().0, "io_failed");
    let logged = String::from_utf8(log.0.lock().unwrap().clone()).unwrap();
    assert!(
        logged.contains("could not be written"),
        "the failure is logged: {logged}"
    );
    assert!(!logged.contains(TOKEN), "{logged}");
    assert!(!format!("{refusals:?}").contains(TOKEN), "{refusals:?}");
}

/// #2999 (P4.3): what a daemon of protocol 132 reports about itself is read with its extra fields,
/// and the three settings the web client uses keep the daemon's own values.
#[test]
fn the_settings_a_daemon_of_132_reports_are_read() {
    let sent = include_str!("../fixtures/daemon_v132/welcome_settings.json");
    let read: micold_core::platform::protocol::messages::DaemonSettings =
        serde_json::from_str(sent).unwrap();
    let kept = serde_json::to_value(read).unwrap();
    assert_eq!(kept["default_ai_cli"], "Codex");
    assert_eq!(kept["plan_usage_enabled"], false);
    assert_eq!(kept["plan_usage_warn_percent"], 65);
}

/// #2999 (US2 scenario 6): each remaining setting of an older daemon is read and changed.
#[tokio::test(flavor = "multi_thread")]
async fn every_remaining_setting_of_an_older_daemon_can_be_changed() {
    let dir = tempfile::tempdir().unwrap();
    let api = Api::start().await;
    let _daemon = api.older_daemon("d1", catalog(dir.path(), vec![])).await;
    let mut ws = api.client().await;
    let read = ws
        .ask(json!({"id":1,"type":"get_settings","daemon":"d1"}))
        .await;
    assert_eq!(read["type"], "settings", "{read}");
    let mut want = read["settings"].clone();
    for (id, name, value) in [
        (2, "pull_requests", json!(false)),
        (3, "github_issues", json!(false)),
        (4, "jira", json!(true)),
        (5, "worktree_guard", json!(false)),
        (6, "save_terminal_history", json!(false)),
        (7, "default_prompt_template", json!("Fix {issue}")),
        (8, "env_include_enabled", json!(false)),
        (9, "env_include_script_path", json!("/srv/env.sh")),
        (10, "env_include_timeout_secs", json!(20)),
    ] {
        assert_ne!(want[name], value, "{name} is already changed");
        want[name] = value.clone();
        let mut ask = json!({"id":id,"type":"update_settings","daemon":"d1"});
        ask[name] = value;
        let changed = ws.ask(ask).await;
        assert_eq!(changed["settings"], want, "{name}: {changed}");
    }
}
