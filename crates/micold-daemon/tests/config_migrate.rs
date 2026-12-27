//! `micold-daemon config --migrate [--dry-run] [<file>]` (#2492, FR-018, US5 scenario 2): the
//! binary removes the retired settings keys, writes the `.bak` once and is idempotent.

use std::path::Path;
use std::process::{Command, Output};

const DAEMON_BIN: &str = env!("CARGO_BIN_EXE_micold-daemon-host");

const SETTINGS: &str = r#"{
  "settings_version": 4,
  "daemon": { "placement": "local_sandbox", "sandbox": { "survive_logout": true }, "container_name": "c" },
  "daemons": [ { "id": 1, "name": "box" } ]
}"#;

fn migrate(args: &[&str], file: &Path) -> Output {
    Command::new(DAEMON_BIN)
        .arg("config")
        .arg("--migrate")
        .args(args)
        .arg(file)
        .output()
        .unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

#[test]
fn a_dry_run_reports_the_keys_and_leaves_the_file_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("settings.json");
    std::fs::write(&file, SETTINGS).unwrap();
    let out = migrate(&["--dry-run"], &file);
    assert_eq!(out.status.code(), Some(0));
    let stdout = text(&out.stdout);
    assert!(stdout.contains("would remove daemon.sandbox"), "{stdout}");
    assert!(
        stdout.contains("would remove daemon.container_name"),
        "{stdout}"
    );
    assert_eq!(std::fs::read_to_string(&file).unwrap(), SETTINGS);
    assert!(!dir.path().join("settings.json.bak").exists());
}

#[test]
fn the_migration_rewrites_the_file_writes_the_backup_and_a_second_run_is_a_no_op() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("settings.json");
    std::fs::write(&file, SETTINGS).unwrap();
    let out = migrate(&[], &file);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let stdout = text(&out.stdout);
    assert!(stdout.contains("removed daemon.sandbox"), "{stdout}");
    assert!(stdout.contains("backup written to"), "{stdout}");
    let after: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert!(after["daemon"].get("sandbox").is_none());
    assert!(after["daemon"].get("container_name").is_none());
    assert_eq!(after["daemon"]["placement"], "local_sandbox");
    assert_eq!(after["daemons"][0]["name"], "box");
    assert_eq!(
        std::fs::read_to_string(dir.path().join("settings.json.bak")).unwrap(),
        SETTINGS
    );

    let written = std::fs::read_to_string(&file).unwrap();
    let again = migrate(&[], &file);
    assert_eq!(again.status.code(), Some(0));
    assert!(text(&again.stdout).contains("nothing to migrate"));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), written);
}

#[test]
fn exit_codes_name_a_missing_file_and_bad_usage() {
    let dir = tempfile::tempdir().unwrap();
    let missing = migrate(&[], &dir.path().join("none.json"));
    assert_eq!(missing.status.code(), Some(1));
    assert!(text(&missing.stderr).contains("none.json"));
    let bad = migrate(&["--bogus"], &dir.path().join("settings.json"));
    assert_eq!(bad.status.code(), Some(2));
    assert!(text(&bad.stderr).contains("usage: micold-daemon config --migrate"));
}
