//! #2225 T020 (US3, FR-004): restoring a saved catalog keeps each session's recorded kind; a
//! record written with no kind restores as terminal. A regression guard: the new-session default
//! must not reach restore, so this passes before and after the change (Constitution I exception).

use micold_core::workspaces::depth::{Depth, Standing};
use std::collections::BTreeMap;
use std::path::Path;

use micold_core::platform::settings::JsonFileSettingsStore;
use micold_core::sessions::occupancy::Additional;
use micold_core::sessions::session::{AiCli, SessionId, SessionKind};
use micold_core::workspaces::project::{Availability, Project};
use micold_core::workspaces::store::{JsonFileStore, ProjectStore};
use micold_core::workspaces::workspace::Workspace;
use micold_daemon::platform::catalog::Catalog;

fn load(store: &Path) -> Catalog {
    Catalog::load(
        Box::new(JsonFileStore::at(store.join("projects.json"))),
        Box::new(JsonFileSettingsStore::at(store.join("settings.json"))),
    )
}

fn kind_of(catalog: &Catalog, project: &Path, id: SessionId) -> SessionKind {
    catalog
        .sessions_for(project)
        .iter()
        .find(|s| s.id == id)
        .map(|s| s.kind)
        .expect("restored")
}

#[test]
fn a_restored_session_keeps_its_recorded_kind() {
    let (store, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (store, project) = (store.path(), project.path());
    JsonFileStore::at(store.join("projects.json"))
        .save(&Workspace {
            projects: vec![Project::new(
                project.to_path_buf(),
                true,
                Availability::Available,
            )],
            active: Some(project.to_path_buf()),
            sessions: BTreeMap::new(),
            worktree_names: BTreeMap::new(),
            ..Default::default()
        })
        .unwrap();
    let mut catalog = load(store);
    let terminal = catalog
        .create_session(
            project,
            "",
            AiCli::ClaudeCode,
            Some(false),
            Additional::Yes,
            Standing::worker(Depth(0)),
        )
        .unwrap();
    let structured = catalog
        .create_session(
            project,
            "",
            AiCli::ClaudeCode,
            None,
            Additional::Yes,
            Standing::worker(Depth(0)),
        )
        .unwrap();
    drop(catalog);

    let restored = load(store);
    assert_eq!(kind_of(&restored, project, terminal), SessionKind::Terminal);
    assert_eq!(
        kind_of(&restored, project, structured),
        SessionKind::Structured
    );
    drop(restored);

    // A record with no kind (written before feature 938) restores as terminal.
    let mut removed = 0;
    for dir in [store, project] {
        strip_kind_in_files(dir, &mut removed);
    }
    assert!(removed > 0, "the saved records carry a kind to remove");
    let restored = load(store);
    assert_eq!(kind_of(&restored, project, terminal), SessionKind::Terminal);
    assert_eq!(
        kind_of(&restored, project, structured),
        SessionKind::Terminal
    );
}

/// [`strip_kind`] in every `.json` file under `dir`, wherever the store keeps a project's state.
fn strip_kind_in_files(dir: &Path, removed: &mut usize) {
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            strip_kind_in_files(&path, removed);
        } else if path.extension().is_some_and(|e| e == "json") {
            let Ok(mut json) =
                serde_json::from_str::<serde_json::Value>(&std::fs::read_to_string(&path).unwrap())
            else {
                continue;
            };
            let before = *removed;
            strip_kind(&mut json, removed);
            if *removed > before {
                std::fs::write(&path, json.to_string()).unwrap();
            }
        }
    }
}

/// Remove every `kind` key holding `"Structured"` or `"Terminal"` under `value`.
fn strip_kind(value: &mut serde_json::Value, removed: &mut usize) {
    match value {
        serde_json::Value::Object(map) => {
            if map
                .get("kind")
                .and_then(|k| k.as_str())
                .is_some_and(|k| k == "Structured" || k == "Terminal")
            {
                map.remove("kind");
                *removed += 1;
            }
            map.values_mut().for_each(|v| strip_kind(v, removed));
        }
        serde_json::Value::Array(items) => items.iter_mut().for_each(|v| strip_kind(v, removed)),
        _ => {}
    }
}
