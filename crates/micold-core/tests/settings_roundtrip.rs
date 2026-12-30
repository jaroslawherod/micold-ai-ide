//! Settings persistence: save→load roundtrip and missing/corrupt recovery to the default
//! (FollowSystem) with the right status (contracts/settings-schema.md; FR-009, FR-019).
//! Runs under `cargo test --no-default-features` against a temp directory.

use micold_core::platform::settings::{
    JsonFileSettingsStore, Settings, SettingsStore, DEFAULT_ENV_INCLUDE_ENABLED,
    DEFAULT_ENV_INCLUDE_TIMEOUT_SECS,
};
use micold_core::workspaces::store::LoadStatus;

#[test]
fn save_then_load_preserves_the_preference() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    let store = JsonFileSettingsStore::at(path);

    store
        .save(&Settings {
            save_terminal_history: false,
            ..Settings::default()
        })
        .unwrap();

    let outcome = store.load();
    assert!(!outcome.settings.save_terminal_history);
    assert_eq!(outcome.status, LoadStatus::Loaded);
}

#[test]
fn missing_file_yields_the_defaults() {
    let dir = tempfile::tempdir().unwrap();
    let store = JsonFileSettingsStore::at(dir.path().join("does-not-exist.json"));

    let outcome = store.load();
    assert_eq!(outcome.settings, Settings::default());
    assert_eq!(outcome.status, LoadStatus::Missing);
}

#[test]
fn corrupt_file_recovers_to_default_and_backs_up() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    std::fs::write(&path, "this is not json").unwrap();
    let store = JsonFileSettingsStore::at(path.clone());

    let outcome = store.load();
    assert_eq!(outcome.settings, Settings::default());
    assert_eq!(outcome.status, LoadStatus::Recovered);
    // The bad file is preserved as a sibling .bak (best-effort).
    assert!(path.with_extension("json.bak").exists());
}

#[test]
fn save_leaves_no_temp_file_behind() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    let store = JsonFileSettingsStore::at(path.clone());

    store.save(&Settings::default()).unwrap();

    assert!(path.exists());
    assert!(!path.with_extension("json.tmp").exists());
}

// Feature 011 (environment-include): schema addition — contracts/settings-schema-addition.md.

#[test]
fn save_then_load_preserves_env_include_fields() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    let store = JsonFileSettingsStore::at(path);

    store
        .save(&Settings {
            env_include_enabled: false,
            env_include_script_path: "/custom/script.sh".to_string(),
            env_include_timeout_secs: 30,
            ..Settings::default()
        })
        .unwrap();

    let outcome = store.load();
    assert!(!outcome.settings.env_include_enabled);
    assert_eq!(
        outcome.settings.env_include_script_path,
        "/custom/script.sh"
    );
    assert_eq!(outcome.settings.env_include_timeout_secs, 30);
}

#[test]
fn pre_011_document_without_env_include_fields_loads_defaults() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    // A pre-011 (v2) settings file has none of the three new fields.
    std::fs::write(&path, r#"{"settings_version":2,"scrollback_lines":10000}"#).unwrap();
    let store = JsonFileSettingsStore::at(path);

    let loaded = store.load().settings;
    assert_eq!(loaded.env_include_enabled, DEFAULT_ENV_INCLUDE_ENABLED);
    assert_eq!(
        loaded.env_include_timeout_secs,
        DEFAULT_ENV_INCLUDE_TIMEOUT_SECS
    );
    assert!(!loaded.env_include_script_path.is_empty());
}

#[test]
fn saved_settings_file_records_the_current_version() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    let store = JsonFileSettingsStore::at(path.clone());

    store.save(&Settings::default()).unwrap();

    let raw = std::fs::read_to_string(&path).unwrap();
    let value: serde_json::Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(value["settings_version"], 4);
}

// -------------------------------------------------------------------------------------------
// Schema v3 → v4 (feature 027): the nested `daemon` block.
//
// The contract is the same one v2 and v3 were added under — missing fields take their defaults,
// so a v3 file loads without a migration step. What is new in v4 is unknown-field preservation
// (rule S-5): the flat schema made losing a key cheap to ignore, and a nested block does not.
// -------------------------------------------------------------------------------------------

/// A verbatim v3 document, as written by the build before this feature.
const V3_DOCUMENT: &str = r#"{
  "settings_version": 3,
  "theme": "dark",
  "scrollback_lines": 12345,
  "env_include_enabled": false,
  "env_include_script_path": "/custom/env.sh",
  "env_include_timeout_secs": 42
}"#;

fn store_with(contents: &str) -> (tempfile::TempDir, JsonFileSettingsStore, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    std::fs::write(&path, contents).unwrap();
    let store = JsonFileSettingsStore::at(path.clone());
    (dir, store, path)
}

#[test]
fn a_v3_document_loads_with_its_settings_and_no_daemon() {
    // Rule S-1/S-4. Upgrading must never cost a user a setting they already had.
    let (_dir, store, _path) = store_with(V3_DOCUMENT);
    let s = store.load().settings;

    assert_eq!(s.env_include_script_path, "/custom/env.sh");
    assert!(s.daemons.is_empty(), "no daemon is made up for it");
}

#[test]
fn an_unknown_root_key_survives_a_load_and_save() {
    // Rule S-5, new in v4. Without this, an older build opening a newer build's file silently
    // drops whatever it did not recognise on the next save.
    let (_dir, store, path) = store_with(
        r#"{"settings_version": 4, "theme": "dark", "a_future_feature": {"kept": true}}"#,
    );
    let loaded = store.load().settings;
    store.save(&loaded).unwrap();

    let raw: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(
        raw.get("a_future_feature").and_then(|v| v.get("kept")),
        Some(&serde_json::Value::Bool(true)),
        "an unrecognised key must survive the round trip"
    );
    assert_eq!(raw.get("settings_version"), Some(&serde_json::json!(4)));
}

#[test]
fn a_full_v4_document_round_trips() {
    let dir = tempfile::tempdir().unwrap();
    let store = JsonFileSettingsStore::at(dir.path().join("settings.json"));

    let settings = Settings {
        save_terminal_history: false,
        env_include_timeout_secs: 42,
        ..Settings::default()
    };

    store.save(&settings).unwrap();
    assert_eq!(store.load().settings, settings);
}

#[test]
fn the_token_never_appears_in_the_written_file() {
    // Rule "Not stored". Settings are a document a user may copy between machines or paste into a
    // bug report; the authentication secret must not travel with it.
    let dir = tempfile::tempdir().unwrap();
    let store = JsonFileSettingsStore::at(dir.path().join("settings.json"));
    let settings = Settings::default();
    store.save(&settings).unwrap();

    let raw = std::fs::read_to_string(dir.path().join("settings.json")).unwrap();
    for forbidden in ["token", "secret"] {
        assert!(
            !raw.to_ascii_lowercase().contains(forbidden),
            "the settings file mentions `{forbidden}`:\n{raw}"
        );
    }
}

// ---------------------------------------------------------------------------------------
// T006 (feature 029) — a third CLI does not disturb the document
// ---------------------------------------------------------------------------------------

// ---------------------------------------------------------------------------------------
// A hand-written settings file that carries no version number (003 BUG-003).
// ---------------------------------------------------------------------------------------

/// Every other field of the document tolerates being absent, and the version number must too.
///
/// It is the one field a person writing the file by hand has no way to guess, and it is the one
/// field nothing in the application reads. Rejecting the document over it moved a complete set of
/// deliberately chosen settings to `settings.json.bak` and started the application on defaults,
/// with nothing said.
#[test]
fn a_document_without_a_version_number_keeps_every_value_it_holds() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    std::fs::write(
        &path,
        r#"{
            "env_include_enabled": false,
            "env_include_script_path": "/custom/env.sh",
            "env_include_timeout_secs": 42
        }"#,
    )
    .unwrap();

    let outcome = JsonFileSettingsStore::at(path.clone()).load();

    assert_eq!(
        outcome.status,
        LoadStatus::Loaded,
        "a document missing only the version number is a document this build can read"
    );
    assert!(!outcome.settings.env_include_enabled);
    assert_eq!(outcome.settings.env_include_script_path, "/custom/env.sh");
    assert_eq!(outcome.settings.env_include_timeout_secs, 42);
    assert!(
        !path.with_extension("json.bak").exists(),
        "the file was moved aside, so the settings in it were discarded"
    );
}

// ---------------------------------------------------------------------------------------
// Feature 040 — the pull request status switch (FR-030)
// ---------------------------------------------------------------------------------------

/// U48. Pull request status is on until the user turns it off (FR-030): on a fresh install, and for
/// a settings file written before the switch existed.
#[test]
fn pull_request_status_is_on_by_default_and_in_a_file_written_before_the_switch() {
    assert!(
        Settings::default().pr_status_enabled,
        "FR-030: on by default"
    );

    let (_dir, store, _path) = store_with(
        r#"{
            "settings_version": 4,
            "theme": "dark",
            "tool_server_enabled": false
        }"#,
    );
    let outcome = store.load();

    assert_eq!(outcome.status, LoadStatus::Loaded);
    assert!(
        outcome.settings.pr_status_enabled,
        "a file that predates the switch never said no, so it reads as on"
    );
}

/// FR-030. `pr_status_enabled: false` was written by every save while off was the default, so it
/// records no choice: it reads as on, and the next save drops it.
#[test]
fn a_false_stored_while_off_was_the_default_reads_as_on_and_is_dropped() {
    let (_dir, store, path) =
        store_with(r#"{ "settings_version": 4, "pr_status_enabled": false }"#);

    assert!(store.load().settings.pr_status_enabled);

    store.update(&mut |_| {}).unwrap();
    let document: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    assert_eq!(document.get("pr_status_enabled"), None);
    assert_eq!(document["pull_request_status"], true);
}

/// FR-030. Turning the switch off is the user's choice and outlives a restart and later saves.
#[test]
fn turning_pull_request_status_off_stays_off() {
    let dir = tempfile::tempdir().unwrap();
    let store = JsonFileSettingsStore::at(dir.path().join("settings.json"));

    store
        .save(&Settings {
            pr_status_enabled: false,
            ..Settings::default()
        })
        .unwrap();
    store.update(&mut |_| {}).unwrap();

    assert!(!store.load().settings.pr_status_enabled);
}

/// U49. Turning the switch on is the user's choice and outlives a restart (FR-030). The field is
/// additive and defaulted, so the document's version stays where it was (data-model §5).
#[test]
fn turning_pull_request_status_on_survives_a_save_and_load_at_the_same_settings_version() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    let store = JsonFileSettingsStore::at(path.clone());

    store
        .save(&Settings {
            pr_status_enabled: true,
            ..Settings::default()
        })
        .unwrap();

    let outcome = store.load();
    assert_eq!(outcome.status, LoadStatus::Loaded);
    assert!(
        outcome.settings.pr_status_enabled,
        "the user turned the switch on; loading the file must not turn it off"
    );
    let document: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    assert_eq!(
        document["settings_version"], 4,
        "an additive, defaulted field does not move the settings version"
    );
}

// ---------------------------------------------------------------------------------------
// Feature 041 — saving terminal history (FR-026, FR-029)
// ---------------------------------------------------------------------------------------

/// U86. Saving is on until the user turns it off (FR-026).
#[test]
fn saving_terminal_history_is_on_by_default() {
    assert!(Settings::default().save_terminal_history);
}

/// U87. A file written before the feature never said no, so it reads as on (FR-029).
#[test]
fn a_settings_file_without_the_history_field_reads_as_on() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    std::fs::write(&path, r#"{ "settings_version": 4, "theme": "dark" }"#).unwrap();

    let outcome = JsonFileSettingsStore::at(path).load();

    assert_eq!(outcome.status, LoadStatus::Loaded);
    assert!(outcome.settings.save_terminal_history);
}

/// U88. Off survives a save and a load (FR-029).
#[test]
fn turning_history_saving_off_survives_a_save_and_load() {
    let dir = tempfile::tempdir().unwrap();
    let store = JsonFileSettingsStore::at(dir.path().join("settings.json"));
    store
        .save(&Settings {
            save_terminal_history: false,
            ..Settings::default()
        })
        .unwrap();

    assert!(!store.load().settings.save_terminal_history);
}

// ---------------------------------------------------------------------------------------
// Feature 1102 — the GitHub issues switch (FR-001, FR-007, SC-003)
// ---------------------------------------------------------------------------------------

/// The switch is on by default, in a file written before it existed and in a corrupt file (which
/// is backed up, not rewritten).
#[test]
fn github_issues_are_on_by_default_in_an_old_file_and_in_a_corrupt_one() {
    assert!(Settings::default().github_issues_enabled);

    let (_dir, store, _path) = store_with(r#"{ "settings_version": 4, "theme": "dark" }"#);
    assert!(store.load().settings.github_issues_enabled);

    let (_dir, store, path) = store_with("{ not json");
    let outcome = store.load();
    assert!(outcome.settings.github_issues_enabled);
    assert_ne!(outcome.status, LoadStatus::Loaded);
    assert!(
        !std::fs::read_to_string(&path)
            .unwrap_or_default()
            .contains("github_issues_enabled"),
        "reading must not rewrite the file"
    );
}

/// Off survives a save and a load without moving the settings version.
#[test]
fn turning_github_issues_off_survives_a_save_and_load() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    let store = JsonFileSettingsStore::at(path.clone());
    store
        .save(&Settings {
            github_issues_enabled: false,
            ..Settings::default()
        })
        .unwrap();
    let outcome = store.load();
    assert_eq!(outcome.status, LoadStatus::Loaded);
    assert!(!outcome.settings.github_issues_enabled);
    let document: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    assert_eq!(document["settings_version"], 4);
    assert_eq!(document["github_issues_enabled"], false);
}

// -------------------------------------------------------------------------------------------
// Feature 1122 (D4, contracts/wire.md): each project's Jira base URL, keyed as its Jira
// connection is. Additive and defaulted, so `settings_version` stays 4.
// -------------------------------------------------------------------------------------------

use micold_core::platform::settings::JiraBaseUrlChange;
use micold_core::trackers::jira::{connection_key, JiraBaseUrl};

fn two_project_keys(dir: &tempfile::TempDir) -> (String, String) {
    (
        connection_key(&dir.path().join("a")),
        connection_key(&dir.path().join("b")),
    )
}

fn base(url: &str) -> JiraBaseUrl {
    JiraBaseUrl::parse(url).expect("valid base URL")
}

#[test]
fn each_projects_jira_base_url_round_trips_under_its_key() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    let store = JsonFileSettingsStore::at(path.clone());
    let (a, b) = two_project_keys(&dir);
    let mut settings = Settings::default();
    settings
        .jira_base_urls
        .insert(a.clone(), base("https://a.atlassian.net"));
    settings
        .jira_base_urls
        .insert(b.clone(), base("https://b.atlassian.net"));

    store.save(&settings).unwrap();

    let document: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(
        document["jira_base_urls"],
        serde_json::json!({ a.clone(): "https://a.atlassian.net", b.clone(): "https://b.atlassian.net" })
    );
    assert_eq!(document["settings_version"], 4);
    let loaded = store.load();
    assert_eq!(loaded.status, LoadStatus::Loaded);
    assert_eq!(loaded.settings.jira_base_urls, settings.jira_base_urls);
}

#[test]
fn no_jira_base_url_writes_no_key_and_a_file_without_it_reads_empty() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    let store = JsonFileSettingsStore::at(path.clone());

    store.save(&Settings::default()).unwrap();

    let document: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert!(document.get("jira_base_urls").is_none(), "{document}");
    let (_dir, store, _) = store_with(r#"{ "settings_version": 4, "theme": "dark" }"#);
    let loaded = store.load();
    assert_eq!(loaded.status, LoadStatus::Loaded);
    assert!(loaded.settings.jira_base_urls.is_empty());
}

#[test]
fn a_jira_base_url_that_does_not_parse_reads_unset_and_the_rest_loads() {
    let document = serde_json::json!({
        "settings_version": 4,
        "theme": "dark",
        "jira_base_urls": {
            "/work/a": "https://a.atlassian.net",
            "/work/b": "http://b.example.com",
        },
    });
    let (_dir, store, _) = store_with(&document.to_string());

    let loaded = store.load();

    assert_eq!(loaded.status, LoadStatus::Loaded);
    let keys: Vec<_> = loaded.settings.jira_base_urls.keys().cloned().collect();
    assert_eq!(keys, vec!["/work/a".to_owned()]);
}

#[test]
fn a_jira_base_url_change_touches_only_its_project() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = two_project_keys(&dir);
    let mut map = std::collections::BTreeMap::new();
    map.insert(b.clone(), base("https://b.atlassian.net"));

    JiraBaseUrlChange {
        project: a.clone(),
        url: Some(base("https://a.atlassian.net")),
    }
    .apply(&mut map);
    assert_eq!(map[&a], base("https://a.atlassian.net"));
    JiraBaseUrlChange {
        project: a.clone(),
        url: Some(base("https://jira.example.com/jira")),
    }
    .apply(&mut map);
    assert_eq!(map[&a], base("https://jira.example.com/jira"));
    assert_eq!(map[&b], base("https://b.atlassian.net"));

    JiraBaseUrlChange {
        project: a.clone(),
        url: None,
    }
    .apply(&mut map);
    assert!(!map.contains_key(&a));
    assert_eq!(map[&b], base("https://b.atlassian.net"));
}

/// Feature 1210 (FR-008, US5): the guard is on until the user turns it off.
#[test]
fn the_worktree_guard_is_on_by_default() {
    assert!(Settings::default().worktree_guard_enabled);
}

/// A file written before the opt-out never said no, so the guard stays on.
#[test]
fn a_settings_file_without_the_worktree_guard_key_reads_as_on() {
    let dir = tempfile::tempdir().unwrap();
    let store = JsonFileSettingsStore::at(dir.path().join("settings.json"));
    std::fs::write(
        dir.path().join("settings.json"),
        r#"{ "settings_version": 4, "theme": "dark" }"#,
    )
    .unwrap();

    let outcome = store.load();

    assert_eq!(outcome.status, LoadStatus::Loaded);
    assert!(outcome.settings.worktree_guard_enabled);
}

/// Off survives a save and a load.
#[test]
fn the_worktree_guard_off_survives_a_save_and_load() {
    let dir = tempfile::tempdir().unwrap();
    let store = JsonFileSettingsStore::at(dir.path().join("settings.json"));
    store
        .save(&Settings {
            worktree_guard_enabled: false,
            ..Settings::default()
        })
        .unwrap();

    assert!(!store.load().settings.worktree_guard_enabled);
}
