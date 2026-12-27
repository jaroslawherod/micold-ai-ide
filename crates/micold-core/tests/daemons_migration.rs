//! Feature 491 (FR-013, R5): a stored registry is authoritative, and an entry this build cannot run
//! is kept as it was saved.

use std::path::Path;

use micold_core::fleet::daemons::{DaemonId, DaemonRuntime};
use micold_core::platform::settings::{JsonFileSettingsStore, Settings, SettingsStore};
use tempfile::TempDir;

const UNSUPPORTED: &str = include_str!("fixtures/daemons/settings_unsupported_kind.json");

fn load(document: &str) -> (TempDir, JsonFileSettingsStore, Settings) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    std::fs::write(&path, document).unwrap();
    let store = JsonFileSettingsStore::at(path);
    let settings = store.load().settings;
    (dir, store, settings)
}

fn saved_json(dir: &Path) -> serde_json::Value {
    serde_json::from_str(&std::fs::read_to_string(dir.join("settings.json")).unwrap()).unwrap()
}

#[test]
fn a_document_with_a_registry_is_never_migrated_again() {
    let (dir, store, mut s) = load(UNSUPPORTED);
    assert_eq!(s.daemons.len(), 2, "the stored list is authoritative");
    s.daemons.remove(0);
    store.save(&s).unwrap();
    let reloaded = store.load().settings;
    assert_eq!(
        reloaded.daemons.len(),
        1,
        "removing every host entry must not bring a migrated one back"
    );
    s.daemons.clear();
    store.save(&s).unwrap();
    assert!(
        store.load().settings.daemons.is_empty(),
        "an empty stored list is still a registry"
    );
    let _ = dir;
}

#[test]
fn an_unknown_runtime_kind_is_unsupported_and_survives_a_save_verbatim() {
    let (dir, store, s) = load(UNSUPPORTED);
    assert!(
        matches!(&s.daemons[1].runtime, DaemonRuntime::Unsupported { kind, .. } if kind == "nomad"),
        "an unknown kind loads as Unsupported"
    );
    store.save(&s).unwrap();
    let json = saved_json(dir.path());
    let original: serde_json::Value = serde_json::from_str(UNSUPPORTED).unwrap();
    assert_eq!(
        json["daemons"][1], original["daemons"][1],
        "an entry this build cannot run is written back unchanged"
    );
}

/// A settings document holding a Kubernetes daemon whose `allowed` names git credentials and an SSH
/// key (#1002 removed both).
fn document_naming_removed_git_credentials() -> String {
    use micold_core::fleet::daemons::{DaemonEntry, DaemonName, DaemonRegistry};
    use micold_core::fleet::kube_settings::KubeSettings;
    let entry = |id, name: &str, runtime| DaemonEntry {
        id: DaemonId(id),
        name: DaemonName::new(name).unwrap(),
        runtime,
        auto_start: false,
        notice: None,
        file: Default::default(),
    };
    let kube = DaemonRuntime::Kubernetes(KubeSettings::new("dev", "micold", &[]));
    let mut settings = Settings::default();
    settings.set_registry(DaemonRegistry::new(vec![entry(1, "Cluster", kube)], 2));
    let mut json = serde_json::to_value(&settings).unwrap();
    json["daemons"][0]["runtime"]["allowed"] = serde_json::json!([
        { "kind": "git_credentials" },
        { "kind": "git_config" },
        { "kind": "git_ssh_key", "key": "/home/u/.ssh/id_ed25519" }
    ]);
    json.to_string()
}

#[test]
fn a_daemon_whose_settings_named_a_removed_git_credential_item_stores_the_notice_once() {
    use micold_core::fleet::daemons::MigrationNotice;
    let (dir, store, mut s) = load(&document_naming_removed_git_credentials());
    for entry in &s.daemons {
        assert_eq!(
            entry.notice,
            Some(MigrationNotice::RemovedGitCredentials),
            "{} named a removed item, so it carries the notice",
            entry.name.as_str()
        );
    }
    store.save(&s).unwrap();
    let saved = std::fs::read_to_string(dir.path().join("settings.json")).unwrap();
    // Quoted: the stored notice's own name, `removed_git_credentials`, contains `git_credentials`.
    for removed in ["\"git_credentials\"", "\"git_ssh_key\"", "id_ed25519"] {
        assert!(
            !saved.contains(removed),
            "{removed} is dropped on save: {saved}"
        );
    }
    // The git configuration share is retired too (#1530): dropped without a trace.
    assert!(!saved.contains("\"git_config\""), "{saved}");
    assert_eq!(
        store.load().settings.daemons[0].notice,
        Some(MigrationNotice::RemovedGitCredentials),
        "the notice survives a save until it is dismissed"
    );

    let mut registry = s.registry();
    assert!(
        registry.dismiss_notice(DaemonId(1)),
        "the notice was there to dismiss"
    );
    assert!(
        !registry.dismiss_notice(DaemonId(1)),
        "dismissing twice changes nothing"
    );
    s.set_registry(registry);
    store.save(&s).unwrap();
    let reloaded = store.load().settings;
    assert!(
        reloaded.daemons.iter().all(|e| e.notice.is_none()),
        "a reload after the dismissal does not raise it again"
    );
}

#[test]
fn the_removed_git_credentials_notice_says_what_went_why_and_what_replaces_it() {
    use micold_core::fleet::daemons::{MigrationNotice, SCOPED_CREDENTIAL};
    let text = MigrationNotice::RemovedGitCredentials.message();
    for item in ["SSH agent", "SSH key", "git credentials"] {
        assert!(text.contains(item), "names {item}: {text}");
    }
    assert!(text.contains("whole git identity"), "says why: {text}");
    assert!(
        text.contains("ending any session"),
        "says an old sandbox is replaced: {text}"
    );
    assert!(
        text.contains(SCOPED_CREDENTIAL),
        "names the replacement: {text}"
    );
}
