//! The stateless daemon (#2126 M9, FR-023, SC-011): outside local mode, once migration step 2 is
//! recorded confirmed, the orchestrator owns every project and setting, so the daemon deletes its
//! `projects.json` and `settings.json` and keeps no catalog on disk. It acts on work orders alone.
//! Local mode (no orchestrator link) keeps its own files (Constitution IV).
//!
//! Checked at startup (a daemon that confirmed under M8 and was upgraded) and on each
//! confirmation; contracts/migration.md, step 4.

use std::path::Path;

/// Whether this daemon must run stateless: it dials an orchestrator (`orchestrated`) and both
/// steps are recorded confirmed in `tokens_dir`. Step 1 uploads the projects, so a daemon whose
/// step 1 record is gone (a retry) still holds the only copy and keeps its files.
pub fn due(tokens_dir: &Path, orchestrated: bool) -> bool {
    orchestrated
        && crate::fleet::migration_files::confirmed(tokens_dir)
        && crate::fleet::migration_files::step_2_confirmed(tokens_dir)
}

/// Delete the daemon's project and settings files in `data_dir`; the number of files removed.
/// Absent files are not an error.
pub fn retire(data_dir: &Path) -> usize {
    let mut removed = FILES
        .iter()
        .filter(|name| std::fs::remove_file(data_dir.join(name)).is_ok())
        .count();
    // The per-project state files (`projects/<id>.json`: bindings, issue source) are the
    // per-project settings; the directory goes when nothing else is in it.
    let projects = data_dir.join("projects");
    if let Ok(entries) = std::fs::read_dir(&projects) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if (name.ends_with(".json") || name.ends_with(".json.lock"))
                && std::fs::remove_file(entry.path()).is_ok()
            {
                removed += 1;
            }
        }
        let _ = std::fs::remove_dir(&projects);
    }
    removed
}

/// The files a stateless daemon does not keep: the catalog and the settings, with the lock
/// sidecars that serialise their writers.
const FILES: [&str; 4] = [
    "projects.json",
    "projects.json.lock",
    "settings.json",
    "settings.json.lock",
];

/// [`retire`] when [`due`]; whether the daemon is stateless.
pub fn retire_if_due(data_dir: &Path, tokens_dir: &Path, orchestrated: bool) -> bool {
    let due = due(tokens_dir, orchestrated);
    if due {
        retire(data_dir);
    }
    due
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fleet::migration_files::CONFIRMED_2;

    fn dirs() -> (tempfile::TempDir, tempfile::TempDir) {
        let data = tempfile::tempdir().unwrap();
        for name in ["projects.json", "settings.json", "settings.json.lock"] {
            std::fs::write(data.path().join(name), "{}").unwrap();
        }
        std::fs::write(data.path().join("keep.txt"), "x").unwrap();
        (data, tempfile::tempdir().unwrap())
    }

    fn confirm_both(tokens: &Path) {
        std::fs::write(tokens.join(crate::fleet::migration_files::CONFIRMED), "id").unwrap();
        std::fs::write(tokens.join(CONFIRMED_2), "id").unwrap();
    }

    fn left(data: &Path) -> Vec<String> {
        let mut names: Vec<_> = std::fs::read_dir(data)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn step_2_confirmed_outside_local_mode_leaves_no_project_or_settings_file() {
        let (data, tokens) = dirs();
        confirm_both(tokens.path());
        assert!(retire_if_due(data.path(), tokens.path(), true));
        assert_eq!(left(data.path()), ["keep.txt"], "SC-011");
    }

    #[test]
    fn a_daemon_that_confirmed_under_m8_and_is_upgraded_deletes_them_at_its_first_start() {
        let (data, tokens) = dirs();
        confirm_both(tokens.path());
        // The startup check is the same call: the files were kept by M8 and are still there.
        assert!(left(data.path()).contains(&"projects.json".to_owned()));
        assert!(retire_if_due(data.path(), tokens.path(), true));
        assert!(!left(data.path()).contains(&"projects.json".to_owned()));
        // Idempotent: a second start finds nothing and still reports stateless.
        assert!(retire_if_due(data.path(), tokens.path(), true));
    }

    /// A daemon whose step 1 (the projects' upload) is not confirmed still holds the only copy of
    /// its projects: a stale step 2 record must not delete them before they reach the orchestrator.
    #[test]
    fn a_daemon_with_step_2_confirmed_but_not_step_1_keeps_its_files() {
        let (data, tokens) = dirs();
        std::fs::write(tokens.path().join(CONFIRMED_2), "id").unwrap();
        assert!(!retire_if_due(data.path(), tokens.path(), true));
        assert_eq!(left(data.path()).len(), 4);
    }

    #[test]
    fn a_daemon_not_yet_stateless_keeps_its_files_after_step_1_and_before_step_2() {
        let (data, tokens) = dirs();
        std::fs::write(
            tokens.path().join(crate::fleet::migration_files::CONFIRMED),
            "id",
        )
        .unwrap();
        assert!(!retire_if_due(data.path(), tokens.path(), true));
        assert_eq!(left(data.path()).len(), 4);
    }

    #[test]
    fn local_mode_keeps_its_own_files_whatever_a_record_says() {
        let (data, tokens) = dirs();
        std::fs::write(tokens.path().join(CONFIRMED_2), "id").unwrap();
        assert!(!retire_if_due(data.path(), tokens.path(), false));
        assert_eq!(left(data.path()).len(), 4, "Constitution IV");
    }

    #[test]
    fn a_stateless_daemon_writes_no_catalog_even_when_it_gains_a_project() {
        use micold_core::platform::settings::JsonFileSettingsStore;
        use micold_core::workspaces::store::JsonFileStore;
        let data = tempfile::tempdir().unwrap();
        let state =
            crate::platform::state::DaemonState::new(crate::platform::catalog::Catalog::load(
                Box::new(JsonFileStore::at(data.path().join("projects.json"))),
                Box::new(JsonFileSettingsStore::at(data.path().join("settings.json"))),
            ));
        let repo = tempfile::tempdir().unwrap();
        std::fs::create_dir(repo.path().join(".git")).unwrap();
        state.add_project(repo.path()).unwrap();
        assert!(
            data.path().join("projects.json").exists(),
            "local mode writes it"
        );
        state.go_stateless(data.path());
        let other = tempfile::tempdir().unwrap();
        std::fs::create_dir(other.path().join(".git")).unwrap();
        state.add_project(other.path()).unwrap();
        state.restore_missing_catalog_file();
        assert!(left(data.path()).is_empty(), "{:?}", left(data.path()));
        assert_eq!(state.catalog_snapshot().projects.len(), 2, "kept in memory");
    }
}
