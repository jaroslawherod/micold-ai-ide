//! Kubernetes is the only runtime (#2492, FR-003, US2): the daemon kinds `daemon.toml` accepts and
//! the runtime variants the registry holds are each in one list, and the list is `[Kubernetes]`
//! (plus `Unsupported` for a saved entry of a removed kind). A new variant stops `every_kind_is_listed`
//! here or `every_runtime_is_listed` in `fleet/daemons.rs` from compiling until someone handles it there;
//! add it to its list too.

use micold_core::fleet::daemons::{DaemonRegistry, DaemonRuntime};
use micold_core::platform::daemon_config::Kind;
use micold_core::platform::settings::{JsonFileSettingsStore, SettingsStore};
use micold_core::workspaces::store::LoadStatus;

/// The kinds and runtime labels this build knows, in one place.
fn variants() -> (Vec<&'static str>, Vec<&'static str>) {
    (
        Kind::ALL.iter().map(|k| k.as_str()).collect(),
        DaemonRuntime::LABELS.to_vec(),
    )
}

/// The match names every kind, so a new one stops this file from compiling until it is handled here.
#[test]
fn every_kind_is_listed() {
    let index = |kind: Kind| match kind {
        Kind::Kubernetes => 0,
    };
    assert_eq!(Kind::ALL.map(index), [0]);
}

#[test]
fn kubernetes_is_the_only_kind_and_runtime() {
    let (kinds, runtimes) = variants();
    assert_eq!(kinds, ["kubernetes"]);
    assert_eq!(runtimes, ["Kubernetes", "Unsupported"]);
}

/// What the build before #2492 M6 saved for one daemon of each removed runtime.
const SAVED: &str = r#"[
  {
    "id": 1,
    "name": "Host",
    "runtime": {
      "kind": "host"
    },
    "auto_start": true
  },
  {
    "id": 2,
    "name": "Box",
    "runtime": {
      "container_name": "micold-daemon",
      "kind": "container",
      "port": 7727,
      "profile": {
        "credentials": [
          "ssh_agent"
        ],
        "image": "ghcr.io/x/y:1"
      }
    },
    "auto_start": false
  },
  {
    "id": 3,
    "name": "Far",
    "runtime": {
      "kind": "ssh",
      "target": {
        "host": "dev.example",
        "port": 2222,
        "user": "me"
      }
    },
    "auto_start": true
  }
]"#;

/// FR-008, SC-007: entries of the removed runtimes load as `Unsupported`, none can be started, and
/// a save writes the bytes that were read, through the settings store as the daemon does it.
#[test]
fn a_registry_of_removed_runtimes_loads_unsupported_and_is_saved_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    let document = format!(r#"{{"settings_version":4,"daemons":{SAVED},"next_daemon_id":4}}"#);
    std::fs::write(&path, document).unwrap();
    let store = JsonFileSettingsStore::at(path.clone());

    let outcome = store.load();
    assert_eq!(outcome.status, LoadStatus::Loaded);
    let kinds: Vec<String> = outcome
        .settings
        .daemons
        .iter()
        .map(|d| match &d.runtime {
            DaemonRuntime::Unsupported { kind, .. } => kind.clone(),
            other => panic!("{other:?} is not a removed runtime"),
        })
        .collect();
    assert_eq!(kinds, ["host", "container", "ssh"]);
    let mut registry: DaemonRegistry = outcome.settings.registry();
    assert!(registry.entries().iter().all(|d| !d.runtime.is_startable()));
    assert!(
        !registry.ensure_wire_ids(),
        "a kept entry gets nothing added"
    );

    store.save(&outcome.settings).unwrap();
    let written: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(
        written["daemons"],
        serde_json::from_str::<serde_json::Value>(SAVED).unwrap()
    );
    assert_eq!(
        serde_json::to_string_pretty(&outcome.settings.daemons).unwrap(),
        SAVED
    );
}

/// FR-018: what the daemon saves never holds a key it refuses at its next start.
#[test]
fn saved_settings_hold_no_retired_key() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    let store = JsonFileSettingsStore::at(path.clone());
    store.save(&Default::default()).unwrap();
    assert_eq!(
        micold_core::platform::settings::retired_settings_refusal(&path),
        None
    );
    std::fs::write(&path, r#"{"daemon":{"sandbox":{}}}"#).unwrap();
    assert_eq!(
        micold_core::platform::settings::retired_settings_refusal(&path).as_deref(),
        Some(
            format!(
                "unsupported config: key \"daemon.sandbox\" in {0} was removed; run micold-daemon config --migrate {0}",
                path.display()
            )
            .as_str()
        )
    );
}
