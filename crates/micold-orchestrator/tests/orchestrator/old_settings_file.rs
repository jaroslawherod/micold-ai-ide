//! #2999 (FR-016, contracts/settings-file.md): a real daemon process starts on the settings file
//! that the version before the change wrote, and is read and changed through the orchestrator.
//!
//! The orchestrator has no token store, so nothing migrates: a daemon that has moved its data
//! deletes the file at start.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::daemon_process::{start, Daemon};
use crate::support::{record_when, Orchestrator, WITHIN};
use crate::ws_support::Api;

/// Written by protocol 132 with every setting at a value other than its default.
const OLD: &str = include_str!("../fixtures/daemon_v132/settings.json");
/// The same with a value of the wrong type for every removed setting.
const WRONG_TYPES: &str = include_str!("../fixtures/daemon_v132/settings_wrong_types.json");

/// What this change removes from the file.
const REMOVED: [&str; 21] = [
    "theme",
    "reduce_motion",
    "suggestion_chips",
    "show_raw_events",
    "folded_origins",
    "filter_open",
    "composer_options_open",
    "dismissed_offers",
    "review_single_keys",
    "diff_layout",
    "setup_commands",
    "desktop_notifications",
    "notification_kinds",
    "long_task_threshold_secs",
    "scrollback_lines",
    "pi_activity_component",
    "tool_server_enabled",
    "cross_session_access",
    "default_ai_cli",
    "plan_usage_enabled",
    "plan_usage_warn_percent",
];

/// A daemon's directory with its settings file, and the process on it.
struct Host {
    dir: tempfile::TempDir,
    link: String,
    process: Option<Daemon>,
}

impl Host {
    /// A daemon linked to `orchestrator` on `settings`, once it is listed online.
    async fn on(settings: &str, orchestrator: &Orchestrator) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let mut host = Self {
            link: format!(
                "[orchestrator_link]\nenabled = true\nsocket = '{}'\n",
                orchestrator.socket.display()
            ),
            process: None,
            dir,
        };
        std::fs::create_dir_all(host.file().parent().unwrap()).unwrap();
        std::fs::write(host.file(), settings).unwrap();
        host.restart();
        record_when(orchestrator, "proc", |r| r["health"] == "online").await;
        host
    }

    fn file(&self) -> PathBuf {
        self.dir.path().join("data").join("settings.json")
    }

    fn stored(&self) -> Value {
        read(&self.file())
    }

    /// Kill the process and start another; its settings can be read once [`settings`] returns.
    fn restart(&mut self) {
        self.process = None;
        self.process = Some(start(self.dir.path(), &self.link).0);
    }
}

fn read(file: &Path) -> Value {
    let text = std::fs::read_to_string(file).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
    serde_json::from_str(&text).unwrap()
}

/// The settings of the daemon as a browser reads them, once the daemon answers.
async fn settings(api: &Api) -> Value {
    let started = Instant::now();
    let mut ws = api.client().await;
    loop {
        let read = ws
            .ask(json!({"id":1,"type":"get_settings","daemon":"proc"}))
            .await;
        if read["type"] == "settings" {
            return read["settings"].clone();
        }
        assert!(started.elapsed() < WITHIN, "never answered: {read}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// The remaining settings of [`OLD`], as the client API names them.
fn remaining() -> Value {
    json!({
        "pull_requests": true, "github_issues": false, "jira": true, "worktree_guard": false,
        "save_terminal_history": false, "default_prompt_template": "Fix {issue}",
        "env_include_enabled": false, "env_include_script_path": "/srv/env.sh",
        "env_include_timeout_secs": 20,
    })
}

#[track_caller]
fn assert_reported(reported: &Value, want: &Value) {
    for (name, value) in want.as_object().unwrap() {
        assert_eq!(&reported[name], value, "{name} in {reported}");
    }
}

/// Scenarios 1 and 3, S1, S3 and the kept part of S4.
#[tokio::test(flavor = "multi_thread")]
async fn a_daemon_keeps_every_remaining_setting_of_its_old_file() {
    let api = Api::start().await;
    let mut host = Host::on(OLD, &api.orchestrator).await;
    assert_reported(&settings(&api).await, &remaining());
    assert_eq!(host.stored(), serde_json::from_str::<Value>(OLD).unwrap());

    let changed = api
        .client()
        .await
        .ask(json!({"id":2,"type":"update_settings","daemon":"proc","worktree_guard":true}))
        .await;
    assert_eq!(changed["type"], "settings", "{changed}");
    host.restart();

    let mut want = remaining();
    want["worktree_guard"] = json!(true);
    assert_reported(&settings(&api).await, &want);
    let (before, after) = (serde_json::from_str::<Value>(OLD).unwrap(), host.stored());
    for (key, value) in before.as_object().unwrap() {
        if key == "worktree_guard_enabled" {
            assert_eq!(after[key], true);
        } else if !REMOVED.contains(&key.as_str()) {
            assert_eq!(&after[key], value, "{key}");
        }
    }
}

/// Scenario 5, S3: the first save drops the removed settings.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "green when the settings are gone (T014)"]
async fn the_first_save_drops_every_removed_setting() {
    let api = Api::start().await;
    let host = Host::on(OLD, &api.orchestrator).await;
    let changed = api
        .client()
        .await
        .ask(json!({"id":2,"type":"update_settings","daemon":"proc","worktree_guard":true}))
        .await;
    assert_eq!(changed["type"], "settings", "{changed}");
    let stored = host.stored();
    let left: Vec<_> = REMOVED
        .iter()
        .filter(|key| stored.get(**key).is_some())
        .collect();
    assert!(left.is_empty(), "{left:?}");
}

/// Scenario 2, S2: the fixed values apply, not the stored ones.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "green when the settings are gone (T014)"]
async fn a_removed_setting_in_the_file_changes_nothing() {
    let api = Api::start().await;
    let _host = Host::on(OLD, &api.orchestrator).await;
    let reported = settings(&api).await;
    assert_eq!(reported["default_provider"], "claude_code", "{reported}");
}

/// Scenario 4: a removed setting of the wrong type does not cost the others.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "green when the settings are gone (T014)"]
async fn a_removed_setting_of_the_wrong_type_is_ignored() {
    let api = Api::start().await;
    let _host = Host::on(WRONG_TYPES, &api.orchestrator).await;
    assert_reported(&settings(&api).await, &remaining());
}
