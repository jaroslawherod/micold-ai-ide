//! Each project's Jira API token on the orchestrator (#2341, FR-005, FR-006, research R2).
//!
//! The value lives only in an owner-only file `<data_dir>/jira-tokens/<file>` (directory 0700,
//! file 0600, written with [`micold_core::platform::owner_only::write`]) and is held as a [`SecretToken`]
//! (redacting `Debug`, no `Serialize`). A project identity such as
//! `remote:github.com/acme-org/app` holds `/` and `:`, so `<file>` is the lower-case hex SHA-256
//! of the identity's UTF-8 bytes: one flat file per project, never a path outside the directory.
//! "Saved" is the file's existence; the registry row stores no value.

use std::io;
use std::path::{Path, PathBuf};

use micold_core::access::scoped_credential::SecretToken;

/// The directory under the data directory that holds the token files.
pub const DIR: &str = "jira-tokens";

/// How `delete_project` names a project's Jira token in its credential list. It holds a space, so
/// no upstream credential name (letters, digits, `.`, `_`, `-`) can be the same.
pub const CREDENTIAL_NAME: &str = "Jira API token";

/// The per-project Jira token files of one orchestrator.
#[derive(Debug, Clone)]
pub struct JiraTokenStore {
    dir: PathBuf,
}

impl JiraTokenStore {
    /// The files under `<data_dir>/jira-tokens`.
    pub fn new(data_dir: &Path) -> Self {
        Self {
            dir: data_dir.join(DIR),
        }
    }

    /// The file name of `project`: the hex SHA-256 of its identity.
    fn file_name(project: &str) -> String {
        use sha2::Digest as _;
        micold_core::platform::protocol::hashing::hex(&sha2::Sha256::digest(project.as_bytes()))
    }

    fn path(&self, project: &str) -> PathBuf {
        self.dir.join(Self::file_name(project))
    }

    /// Whether a token is saved for `project`.
    pub fn saved(&self, project: &str) -> bool {
        self.path(project).is_file()
    }

    /// Store `value` for `project`, replacing any earlier one; the file is owner-only before any
    /// byte of the value reaches it.
    pub fn set(&self, project: &str, value: &SecretToken) -> io::Result<()> {
        micold_core::platform::owner_only::write(
            &self.dir,
            &Self::file_name(project),
            value.expose().as_bytes(),
        )
        .map(drop)
    }

    /// Remove `project`'s token; removing a missing one is fine.
    pub fn clear(&self, project: &str) -> io::Result<()> {
        match std::fs::remove_file(self.path(project)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }

    /// The token saved for `project`; `None` when there is none, it is blank, or the file cannot
    /// be read (logged naming the project, never the value).
    pub fn read(&self, project: &str) -> Option<SecretToken> {
        match std::fs::read_to_string(self.path(project)) {
            Ok(text) => Some(text.trim())
                .filter(|t| !t.is_empty())
                .map(SecretToken::new),
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            Err(error) => {
                tracing::warn!(project, error = %error, "a project's Jira token cannot be read");
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt as _;

    use super::*;

    const APP: &str = "remote:github.com/acme-org/app";
    const TOOL: &str = "remote:github.com/acme-org/tool";

    fn mode(path: &Path) -> u32 {
        std::fs::metadata(path).unwrap().permissions().mode() & 0o777
    }

    #[test]
    fn a_token_is_saved_read_replaced_and_cleared_per_project() {
        let data = tempfile::tempdir().unwrap();
        let store = JiraTokenStore::new(data.path());
        assert!(!store.saved(APP));
        assert!(store.read(APP).is_none());
        store.clear(APP).unwrap();

        store.set(APP, &SecretToken::new("jira-one")).unwrap();
        assert!(store.saved(APP));
        assert!(!store.saved(TOOL), "another project's token is its own");
        assert_eq!(store.read(APP).unwrap().expose(), "jira-one");
        store.set(APP, &SecretToken::new("jira-two")).unwrap();
        assert_eq!(store.read(APP).unwrap().expose(), "jira-two");

        store.set(TOOL, &SecretToken::new("jira-tool")).unwrap();
        store.clear(APP).unwrap();
        assert!(!store.saved(APP));
        assert!(store.read(APP).is_none());
        assert_eq!(store.read(TOOL).unwrap().expose(), "jira-tool");
    }

    #[test]
    fn the_file_is_owner_only_in_an_owner_only_directory_named_by_a_hash() {
        let data = tempfile::tempdir().unwrap();
        let store = JiraTokenStore::new(data.path());
        store.set(APP, &SecretToken::new("jira-one")).unwrap();
        let dir = data.path().join(DIR);
        assert_eq!(mode(&dir), 0o700);
        let files: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|f| f.unwrap().path())
            .collect();
        assert_eq!(files.len(), 1, "{files:?}");
        assert_eq!(mode(&files[0]), 0o600);
        let name = files[0].file_name().unwrap().to_str().unwrap();
        assert_eq!(name.len(), 64, "{name}");
        assert!(
            name.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f')),
            "{name}"
        );
    }

    #[test]
    fn neither_the_value_nor_the_store_shows_the_token_in_debug() {
        let data = tempfile::tempdir().unwrap();
        let store = JiraTokenStore::new(data.path());
        store.set(APP, &SecretToken::new("jira-secret-77")).unwrap();
        let shown = format!("{:?} {:?}", store.read(APP), store);
        assert!(!shown.contains("jira-secret-77"), "{shown}");
    }
}
