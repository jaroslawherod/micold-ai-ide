//! Settings persistence: save→load roundtrip and missing/corrupt recovery to the default
//! (FollowSystem) with the right status (contracts/settings-schema.md; FR-009, FR-019).
//! Runs under `cargo test --no-default-features` against a temp directory.

use micold_core::platform::mcp::policy::CrossSessionAccess;
use micold_core::platform::settings::{
    JsonFileSettingsStore, Settings, SettingsStore, DEFAULT_ENV_INCLUDE_ENABLED,
    DEFAULT_ENV_INCLUDE_TIMEOUT_SECS,
};
use micold_core::platform::theme::ThemePreference;
use micold_core::workspaces::store::LoadStatus;

#[test]
fn save_then_load_preserves_the_preference() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    let store = JsonFileSettingsStore::at(path);

    store
        .save(&Settings {
            theme: ThemePreference::Dark,
            ..Settings::default()
        })
        .unwrap();

    let outcome = store.load();
    assert_eq!(outcome.settings.theme, ThemePreference::Dark);
    assert_eq!(outcome.status, LoadStatus::Loaded);
}

#[test]
fn missing_file_yields_default_follow_system() {
    let dir = tempfile::tempdir().unwrap();
    let store = JsonFileSettingsStore::at(dir.path().join("does-not-exist.json"));

    let outcome = store.load();
    assert_eq!(outcome.settings, Settings::default());
    assert_eq!(outcome.settings.theme, ThemePreference::FollowSystem);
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

/// Feature 482 (T007, R12): a file written before the diff layout existed loads as unified.
#[test]
fn a_settings_file_without_the_diff_layout_loads_as_unified() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    std::fs::write(&path, r#"{"settings_version":4,"scrollback_lines":10000}"#).unwrap();
    let loaded = JsonFileSettingsStore::at(path.clone()).load().settings;
    assert_eq!(
        loaded.diff_layout,
        micold_core::platform::settings::DiffLayout::Unified
    );

    let side = Settings {
        diff_layout: micold_core::platform::settings::DiffLayout::SideBySide,
        ..Settings::default()
    };
    JsonFileSettingsStore::at(path.clone()).save(&side).unwrap();
    let back = JsonFileSettingsStore::at(path).load().settings;
    assert_eq!(
        back.diff_layout,
        micold_core::platform::settings::DiffLayout::SideBySide
    );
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

use micold_core::fleet::sandbox::placement::PlacementKind;
use micold_core::fleet::sandbox::{
    Bytes, MilliCpus, ResourceBudget, MIN_MEMORY, MIN_MILLI_CPUS, MIN_PIDS, MIN_STORAGE,
};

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
fn a_v3_document_loads_with_the_host_placement_and_a_default_sandbox() {
    // Rule S-1/S-4. Upgrading the app must never move a user into the sandbox, and must never
    // cost them a setting they already had.
    let (_dir, store, _path) = store_with(V3_DOCUMENT);
    let s = store.load().settings;

    assert_eq!(s.theme, ThemePreference::Dark);
    assert_eq!(s.scrollback_lines, 12_345);
    assert_eq!(s.env_include_script_path, "/custom/env.sh");
    assert_eq!(s.daemon.placement, PlacementKind::HostProcess);
    assert_eq!(s.daemon.sandbox, Default::default());
}

#[test]
fn a_v3_document_shares_no_credentials() {
    // Rule S-3, stated separately from S-1 because it is the one default in this feature that is
    // a security property rather than a convenience.
    let (_dir, store, _path) = store_with(V3_DOCUMENT);
    assert!(store.load().settings.daemon.sandbox.credentials.is_empty());
}

#[test]
fn each_missing_level_of_the_daemon_block_resolves_to_its_default() {
    // Rule S-2: partial documents are normal, not corrupt. Three shapes a real file can take.
    for doc in [
        r#"{"settings_version": 4}"#,
        r#"{"settings_version": 4, "daemon": {}}"#,
        r#"{"settings_version": 4, "daemon": {"sandbox": {}}}"#,
    ] {
        let (_dir, store, _path) = store_with(doc);
        let s = store.load().settings;
        assert_eq!(s.daemon.placement, PlacementKind::HostProcess, "for {doc}");
        assert_eq!(s.daemon.sandbox, Default::default(), "for {doc}");
    }
}

#[test]
fn an_unknown_credential_entry_is_dropped_and_the_rest_survive() {
    // A file written by a newer build naming a share this one has never heard of. Failing the
    // whole load over it would lock the user out of their settings for a forward-compatible file.
    let (_dir, store, _path) = store_with(
        r#"{"settings_version": 4, "daemon": {"sandbox": {"credentials": ["some_future_share", "ai_cli_auth"]}}}"#,
    );
    let creds = store.load().settings.daemon.sandbox.credentials;
    assert_eq!(creds.len(), 1);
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
fn an_out_of_range_budget_is_clamped_on_read_and_reported() {
    // Rule S-7. A hand-edited file opens the app with a corrected value, not an error dialog —
    // the refusal path is the *view*, where the user typed the number themselves.
    let (_dir, store, _path) = store_with(
        r#"{"settings_version": 4, "daemon": {"sandbox": {"budget":
            {"cpus_milli": 2000, "memory_bytes": 1048576, "pids": 1, "storage_bytes": null}}}}"#,
    );
    let budget = store.load().settings.daemon.sandbox.budget;
    assert_eq!(budget.memory_bytes, Some(MIN_MEMORY));
    assert_eq!(budget.pids, Some(MIN_PIDS));
    // A value already in range is left exactly as it was.
    assert_eq!(budget.cpus_milli, Some(MilliCpus(2000)));
}

/// T080, US4 scenario 5. The other half of the range: a hand-edited file is corrected on read,
/// but a value the user typed is **refused**, and the refusal names the range.
///
/// The two are deliberately different. Correcting a file the user did not write is helpful;
/// correcting a number they just typed is the application deciding it knows better and saying
/// nothing about it — and the number they typed is usually one they had a reason for.
#[test]
fn a_below_minimum_limit_is_refused_on_save() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    let store = JsonFileSettingsStore::at(path.clone());

    let mut settings = Settings::default();
    settings.daemon.placement = PlacementKind::LocalSandbox;
    settings.daemon.sandbox.budget = ResourceBudget {
        cpus_milli: Some(MilliCpus(1)),
        memory_bytes: Some(Bytes::from_mib(1)),
        pids: Some(1),
        storage_bytes: Some(Bytes::from_mib(1)),
    };

    let refused = store
        .save(&settings)
        .expect_err("a budget this small must be refused");
    let message = refused.to_string();

    for (field, minimum, unit) in [
        ("processor", u64::from(MIN_MILLI_CPUS.0), "millicpus"),
        ("memory", MIN_MEMORY.as_mib(), "MiB"),
        ("processes", u64::from(MIN_PIDS), "processes"),
        ("storage", MIN_STORAGE.as_mib(), "MiB"),
    ] {
        assert!(
            message.contains(field),
            "the refusal does not say which limit: {message}"
        );
        assert!(
            message.contains(&minimum.to_string()) && message.contains(unit),
            "the refusal does not name {field}'s accepted range: {message}"
        );
    }

    assert!(
        !path.exists(),
        "the refusal still wrote the file, so the limit was accepted after all"
    );
}

/// And a refusal leaves what was already saved untouched.
///
/// A save that half-applies is worse than one that fails: the user fixes the number the message
/// named and saves again, and the settings they never touched have moved underneath them.
#[test]
fn a_refused_save_does_not_disturb_the_stored_document() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    let store = JsonFileSettingsStore::at(path.clone());

    let mut good = Settings::default();
    good.daemon.placement = PlacementKind::LocalSandbox;
    good.scrollback_lines = 4242;
    store.save(&good).expect("a default budget is in range");
    let written = std::fs::read_to_string(&path).unwrap();

    let mut bad = good.clone();
    bad.scrollback_lines = 9999;
    bad.daemon.sandbox.budget.pids = Some(1);
    assert!(store.save(&bad).is_err());

    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        written,
        "the refused save still rewrote the document"
    );
    assert_eq!(store.load().settings.scrollback_lines, 4242);
}

/// A limit left unset is not a violation, however small the minimums are.
///
/// `None` means "leave the runtime's default" (rule RB-2), which cannot be below anything.
#[test]
fn an_unset_limit_saves_without_complaint() {
    let dir = tempfile::tempdir().unwrap();
    let store = JsonFileSettingsStore::at(dir.path().join("settings.json"));

    let mut settings = Settings::default();
    settings.daemon.placement = PlacementKind::LocalSandbox;
    settings.daemon.sandbox.budget = ResourceBudget {
        cpus_milli: None,
        memory_bytes: None,
        pids: None,
        storage_bytes: None,
    };
    store
        .save(&settings)
        .expect("nothing is set, so nothing is out of range");
}

#[test]
fn a_full_v4_document_round_trips() {
    let dir = tempfile::tempdir().unwrap();
    let store = JsonFileSettingsStore::at(dir.path().join("settings.json"));

    let mut settings = Settings::default();
    settings.daemon.placement = PlacementKind::LocalSandbox;
    settings.daemon.sandbox.budget = ResourceBudget {
        cpus_milli: Some(MilliCpus(4000)),
        memory_bytes: Some(Bytes::from_mib(8192)),
        pids: Some(1024),
        storage_bytes: Some(Bytes::from_mib(16384)),
    };
    settings
        .daemon
        .sandbox
        .credentials
        .insert(micold_core::fleet::sandbox::CredentialShare::AiCliAuth);

    store.save(&settings).unwrap();
    assert_eq!(store.load().settings, settings);
}

#[test]
fn the_token_never_appears_in_the_written_file() {
    // Rule "Not stored". Settings are a document a user may copy between machines or paste into a
    // bug report; the authentication secret must not travel with it.
    let dir = tempfile::tempdir().unwrap();
    let store = JsonFileSettingsStore::at(dir.path().join("settings.json"));
    let mut settings = Settings::default();
    settings.daemon.placement = PlacementKind::LocalSandbox;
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

use micold_core::sessions::session::AiCli;

#[test]
fn a_settings_file_written_before_pi_existed_loads_unchanged() {
    // FR-002, SC-003. Written by hand at the shape the two-CLI version wrote — a real
    // `default_ai_cli` key naming one of the two CLIs that existed then — because that is the
    // file this release has to open. `settings_version` does not move for a new enum member, so
    // a document written by the previous version is not an older schema and must not be treated
    // as one.
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("settings.json"),
        r#"{
            "settings_version": 4,
            "theme": "dark",
            "scrollback_lines": 12000,
            "env_include_enabled": true,
            "env_include_script_path": "/home/u/.bashrc",
            "env_include_timeout_secs": 10,
            "default_ai_cli": "Copilot"
        }"#,
    )
    .unwrap();

    let outcome = JsonFileSettingsStore::at(dir.path().join("settings.json")).load();

    assert_eq!(
        outcome.status,
        LoadStatus::Loaded,
        "a document written before Pi existed is a current document, not a recovered one"
    );
    assert_eq!(outcome.settings.default_ai_cli, AiCli::Copilot);
    assert_eq!(outcome.settings.theme, ThemePreference::Dark);
    assert_eq!(
        outcome.settings.scrollback_lines, 12_000,
        "and nothing else in it moved — the new member is a value the field can hold, not a \
         change to the field"
    );
}

#[test]
fn the_default_cli_round_trips_the_third_choice() {
    let dir = tempfile::tempdir().unwrap();
    let store = JsonFileSettingsStore::at(dir.path().join("settings.json"));

    store
        .save(&Settings {
            default_ai_cli: AiCli::Pi,
            ..Settings::default()
        })
        .unwrap();

    assert_eq!(store.load().settings.default_ai_cli, AiCli::Pi);

    // And it is written under the name the enum persists, so a file this version writes is one a
    // human can read and an older version can be told about.
    let raw = std::fs::read_to_string(dir.path().join("settings.json")).unwrap();
    assert!(
        raw.contains("\"default_ai_cli\": \"Pi\""),
        "the document should name the choice plainly:\n{raw}"
    );
}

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
            "theme": "dark",
            "scrollback_lines": 12345,
            "env_include_enabled": false,
            "env_include_script_path": "/custom/env.sh",
            "env_include_timeout_secs": 42,
            "default_ai_cli": "Pi",
            "pi_activity_component": false
        }"#,
    )
    .unwrap();

    let outcome = JsonFileSettingsStore::at(path.clone()).load();

    assert_eq!(
        outcome.status,
        LoadStatus::Loaded,
        "a document missing only the version number is a document this build can read"
    );
    assert_eq!(outcome.settings.theme, ThemePreference::Dark);
    assert_eq!(outcome.settings.scrollback_lines, 12_345);
    assert!(!outcome.settings.env_include_enabled);
    assert_eq!(outcome.settings.env_include_script_path, "/custom/env.sh");
    assert_eq!(outcome.settings.env_include_timeout_secs, 42);
    assert_eq!(outcome.settings.default_ai_cli, AiCli::Pi);
    assert!(!outcome.settings.pi_activity_component);
    assert!(
        !path.with_extension("json.bak").exists(),
        "the file was moved aside, so the settings in it were discarded"
    );
}

// ---------------------------------------------------------------------------------------
// Feature 034 — the tool server's binding toggle (FR-004)
// ---------------------------------------------------------------------------------------

/// U72. The binding is what makes the tools reach an agent with no setup, so it is on until the
/// user turns it off (FR-004: "default: on").
#[test]
fn the_tool_server_binding_is_on_by_default() {
    assert!(
        Settings::default().tool_server_enabled,
        "FR-004 makes the binding the default; a fresh install must bind its sessions"
    );
}

/// U73. A file written before the toggle existed is a user who never turned the binding off.
#[test]
fn a_settings_file_written_before_the_toggle_loads_with_the_binding_on() {
    let (_dir, store, _path) = store_with(
        r#"{
            "settings_version": 4,
            "theme": "dark",
            "pi_activity_component": false
        }"#,
    );

    let outcome = store.load();

    assert_eq!(outcome.status, LoadStatus::Loaded);
    assert!(
        outcome.settings.tool_server_enabled,
        "a file that predates the toggle never said no, so the binding stays on"
    );
}

/// U74. Turning the binding off is a choice the user makes once; it outlives a restart.
#[test]
fn turning_the_tool_server_binding_off_survives_a_save_and_load() {
    let dir = tempfile::tempdir().unwrap();
    let store = JsonFileSettingsStore::at(dir.path().join("settings.json"));

    store
        .save(&Settings {
            tool_server_enabled: false,
            ..Settings::default()
        })
        .unwrap();

    assert!(
        !store.load().settings.tool_server_enabled,
        "the user turned the binding off; loading the file must not turn it back on"
    );
}

// ---------------------------------------------------------------------------------------
// Feature 034 — "Let agents read and type into other sessions" (FR-016)
// ---------------------------------------------------------------------------------------

/// U76. The user chose Auto as the default (decision D6).
#[test]
fn the_cross_session_option_is_auto_by_default() {
    assert_eq!(
        Settings::default().cross_session_access,
        CrossSessionAccess::Auto
    );
}

/// U77. A file written before the option existed is a user who never tightened it.
#[test]
fn a_settings_file_written_before_the_cross_session_option_loads_auto() {
    let (_dir, store, _path) = store_with(
        r#"{
            "settings_version": 4,
            "theme": "dark",
            "tool_server_enabled": false
        }"#,
    );

    let outcome = store.load();

    assert_eq!(outcome.status, LoadStatus::Loaded);
    assert_eq!(
        outcome.settings.cross_session_access,
        CrossSessionAccess::Auto
    );
}

/// U78. Tightening the option is a choice that outlives a restart: neither value may load as Auto.
#[test]
fn confirm_each_send_and_off_each_survive_a_save_and_load() {
    for chosen in [CrossSessionAccess::ConfirmEachSend, CrossSessionAccess::Off] {
        let dir = tempfile::tempdir().unwrap();
        let store = JsonFileSettingsStore::at(dir.path().join("settings.json"));

        store
            .save(&Settings {
                cross_session_access: chosen,
                ..Settings::default()
            })
            .unwrap();

        let outcome = store.load();
        assert_eq!(outcome.status, LoadStatus::Loaded);
        assert_eq!(outcome.settings.cross_session_access, chosen);
    }
}

/// The stored spelling is part of the settings file's contract: a hand edit uses these words.
#[test]
fn the_cross_session_option_is_stored_in_snake_case() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    let store = JsonFileSettingsStore::at(path.clone());
    store
        .save(&Settings {
            cross_session_access: CrossSessionAccess::ConfirmEachSend,
            ..Settings::default()
        })
        .unwrap();

    let document: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    assert_eq!(document["cross_session_access"], "confirm_each_send");
}

/// A value this build does not know (a mistyped hand edit, or a value a later build wrote) reads
/// as `Off`, the value that allows nothing, and the rest of the file is kept. It must not read as
/// `Auto`, and it must not send the whole file to `.bak` (M6 review A, F6).
#[test]
fn an_unknown_cross_session_value_reads_as_off_and_keeps_the_rest_of_the_file() {
    for unknown in [r#""confirm""#, r#""AUTO""#, "7", "null"] {
        let (_dir, store, _path) = store_with(&format!(
            r#"{{
                "settings_version": 4,
                "theme": "dark",
                "tool_server_enabled": false,
                "cross_session_access": {unknown}
            }}"#
        ));

        let outcome = store.load();

        assert_eq!(outcome.status, LoadStatus::Loaded, "{unknown}");
        assert_eq!(
            outcome.settings.cross_session_access,
            CrossSessionAccess::Off,
            "{unknown}"
        );
        assert!(
            !outcome.settings.tool_server_enabled,
            "{unknown}: the rest of the file is kept"
        );
    }
}

// ---------------------------------------------------------------------------------------
// Feature 040 — the pull request status switch (FR-030)
// ---------------------------------------------------------------------------------------

/// U48. Nothing is read from GitHub until the user asks for it: the switch is off on a fresh
/// install, and off for a user whose settings file was written before the switch existed.
#[test]
fn pull_request_status_is_off_by_default_and_in_a_file_written_before_the_switch() {
    assert!(
        !Settings::default().pr_status_enabled,
        "FR-030: the switch is off until the user turns it on"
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
        !outcome.settings.pr_status_enabled,
        "a file that predates the switch never said yes, so it reads as off"
    );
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
    std::fs::write(
        &path,
        r#"{ "settings_version": 4, "theme": "dark", "pi_activity_component": false }"#,
    )
    .unwrap();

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

/// Feature 551 (T032, U18, A12): the folded origins round-trip, an older file loads none, and the
/// field is additive, so the version stays where it was.
#[test]
fn folded_origins_round_trip_and_an_older_file_loads_none() {
    use micold_core::sessions::session::SessionId;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    std::fs::write(&path, r#"{"settings_version":4,"scrollback_lines":10000}"#).unwrap();
    let store = JsonFileSettingsStore::at(path.clone());
    assert!(store.load().settings.folded_origins.is_empty());

    let (a, b) = (SessionId::new(), SessionId::new());
    let folded = Settings {
        folded_origins: [a, b].into_iter().collect(),
        ..Settings::default()
    };
    store.save(&folded).unwrap();
    let back = JsonFileSettingsStore::at(path.clone()).load().settings;
    assert_eq!(back.folded_origins, folded.folded_origins);

    let value: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    assert_eq!(value["settings_version"], 4);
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
    assert_eq!(loaded.settings.theme, ThemePreference::Dark);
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

/// #1664 FR-009: `show_raw_events` is off by default, a file without the key reads as off, on
/// survives a save and a load, and saving it touches no other key.
#[test]
fn show_raw_events_defaults_off_and_round_trips() {
    assert!(!Settings::default().show_raw_events, "off by default");

    let dir = tempfile::tempdir().unwrap();
    let store = JsonFileSettingsStore::at(dir.path().join("settings.json"));
    std::fs::write(
        dir.path().join("settings.json"),
        r#"{ "settings_version": 4, "theme": "dark" }"#,
    )
    .unwrap();
    assert!(
        !store.load().settings.show_raw_events,
        "a file without the key reads as off"
    );

    let on = Settings {
        show_raw_events: true,
        theme: ThemePreference::Dark,
        ..Settings::default()
    };
    store.save(&on).unwrap();
    let loaded = store.load().settings;
    assert!(loaded.show_raw_events, "loads back on");
    assert_eq!(loaded, on, "other keys are untouched");
}
