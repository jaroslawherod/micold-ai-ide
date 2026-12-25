//! The daemon-wide environment allowlist, read and written through the daemon's own configuration
//! file (#2175, FR-045): `session.env_allowlist`.
//!
//! The web orchestrator spawns no daemon and a client has no shell on the machine, so the daemon
//! rewrites the `[session]` table's `env_allowlist` key of the file it started with, every other
//! table, key and comment kept, as [`crate::platform::startup_edit`] does for the start script. Names only;
//! a reserved name is refused (`env_reserved`) before anything is written, and the rendered file is
//! checked as the daemon loads it. The file watcher applies the change to sessions started later.

use std::path::Path;

use micold_core::platform::daemon_config::DaemonConfig;

use crate::platform::startup_edit::{editable, not_editable, replace_file, Refusal};

/// What the daemon-wide allowlist of the file at `config_path` (absolute) is now, or the applied
/// one when the file does not load: the watcher may hold a newer file back.
fn on_disk(config_path: &Path, applied: &DaemonConfig) -> Vec<String> {
    let mut names = std::fs::read_to_string(config_path)
        .ok()
        .and_then(|text| {
            micold_core::platform::daemon_config::parse(&text, &config_path.display().to_string())
                .ok()
        })
        .map_or_else(
            || applied.session.env_allowlist.clone(),
            |now| now.session.env_allowlist,
        );
    names.sort();
    names
}

/// Whether the daemon may change its allowlist, and the names as the file at `config_path`
/// (absolute) has them. **Blocking.**
pub fn read(config_path: &Path, applied: &DaemonConfig) -> (bool, Vec<String>) {
    (editable(applied), on_disk(config_path, applied))
}

/// `text` with `session.env_allowlist` set to `names` (the key is removed for none); every other
/// key and comment kept. The result is checked as the daemon would load it.
fn render(text: &str, origin: &str, names: &[String]) -> Result<String, Refusal> {
    use toml_edit::{value, Array, DocumentMut, Item, Table};
    let mut doc: DocumentMut = text.parse().map_err(|e: toml_edit::TomlError| Refusal {
        code: "config_invalid",
        message: e.message().to_owned(),
    })?;
    if names.is_empty() {
        if let Some(session) = doc.get_mut("session").and_then(Item::as_table_like_mut) {
            session.remove("env_allowlist");
        }
    } else {
        if doc.get("session").is_none() {
            doc.insert("session", Item::Table(Table::new()));
        }
        let Some(session) = doc.get_mut("session").and_then(Item::as_table_like_mut) else {
            return Err(Refusal {
                code: "config_invalid",
                message: "`session` is not a table".to_owned(),
            });
        };
        session.insert(
            "env_allowlist",
            value(names.iter().map(String::as_str).collect::<Array>()),
        );
    }
    let out = doc.to_string();
    micold_core::platform::daemon_config::parse(&out, origin).map_err(|errors| {
        let shown = errors
            .iter()
            .find(|e| e.severity == micold_core::platform::daemon_config::Severity::Error);
        Refusal {
            code: "config_invalid",
            message: shown.map_or_else(
                || "the configuration would not load".to_owned(),
                |e| format!("{}: {}", e.key, e.message),
            ),
        }
    })?;
    Ok(out)
}

/// Write `names` as the daemon-wide allowlist of the file at `config_path` (absolute), which
/// `config` was loaded from; answers the names as the written file has them. Names are trimmed,
/// sorted and deduplicated; a reserved or malformed one refuses the whole write. **Blocking.**
///
/// # Errors
/// [`Refusal`]: `not_editable`, `env_reserved`, `env_name_invalid`, `config_invalid` or `io_failed`.
pub fn write(
    config_path: &Path,
    config: &DaemonConfig,
    names: &[String],
) -> Result<Vec<String>, Refusal> {
    if !editable(config) {
        return Err(not_editable());
    }
    let mut names =
        micold_core::sessions::session_env::normalize_allowlist(names).map_err(|refusal| {
            Refusal {
                code: refusal.code(),
                message: refusal.to_string(),
            }
        })?;
    names.sort();
    let origin = config_path.display().to_string();
    let io_failed = |err: &std::io::Error| {
        tracing::warn!(%err, "the environment allowlist could not be saved");
        Refusal {
            code: "io_failed",
            message: "the configuration file could not be written".to_owned(),
        }
    };
    let text = std::fs::read_to_string(config_path).map_err(|e| io_failed(&e))?;
    let rendered = render(&text, &origin, &names)?;
    let target = std::fs::canonicalize(config_path).unwrap_or_else(|_| config_path.into());
    let like = std::fs::metadata(&target).ok();
    replace_file(&target, rendered.as_bytes(), like.as_ref()).map_err(|e| io_failed(&e))?;
    Ok(names)
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: &str =
        "schema = 1\n# kept comment\n[daemon]\nname = \"t\"\nkind = \"kubernetes\"\n";

    fn config_in(dir: &Path, text: &str) -> (std::path::PathBuf, DaemonConfig) {
        let path = dir.join("daemon.toml");
        std::fs::write(&path, text).unwrap();
        let config = micold_core::platform::daemon_config::parse(text, "test").unwrap();
        (path, config)
    }

    #[test]
    fn names_are_written_sorted_into_the_session_table_and_read_back() {
        let dir = tempfile::tempdir().unwrap();
        let (path, config) = config_in(dir.path(), BASE);
        let written = write(
            &path,
            &config,
            &["Z_VAR".into(), " A_VAR ".into(), "Z_VAR".into()],
        )
        .unwrap();
        assert_eq!(written, vec!["A_VAR", "Z_VAR"]);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(
            text.contains("# kept comment"),
            "other content kept: {text}"
        );
        assert_eq!(read(&path, &config), (true, written));
    }

    #[test]
    fn a_reserved_or_malformed_name_refuses_and_leaves_the_file_alone() {
        let dir = tempfile::tempdir().unwrap();
        let (path, config) = config_in(dir.path(), BASE);
        let reserved = write(&path, &config, &["GITHUB_TOKEN".into()]).unwrap_err();
        assert_eq!(reserved.code, "env_reserved");
        let malformed = write(&path, &config, &["1BAD".into()]).unwrap_err();
        assert_eq!(malformed.code, "env_name_invalid");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), BASE);
    }

    #[test]
    fn an_empty_list_removes_the_key() {
        let dir = tempfile::tempdir().unwrap();
        let (path, config) = config_in(dir.path(), BASE);
        write(&path, &config, &["A_VAR".into()]).unwrap();
        write(&path, &config, &[]).unwrap();
        assert_eq!(read(&path, &config), (true, Vec::new()));
        assert!(!std::fs::read_to_string(&path)
            .unwrap()
            .contains("env_allowlist"));
    }
}
