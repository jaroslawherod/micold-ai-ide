//! The files of a coordinator's state area that the user reads and edits (#3160): which paths are
//! served, which may be written, and how a version is named. Pure: the daemon does the disk work.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// The largest file that is shown or written, in bytes.
pub const MAX_BYTES: usize = 256 * 1024;

/// The most files one listing holds.
pub const MAX_FILES: usize = 500;

/// Whether `path` (relative to the area, `/` separated) may be served at all: no empty, `.`, `..`
/// or hidden component, no backslash or NUL, nothing absolute.
#[must_use]
pub fn served(path: &str) -> bool {
    !path.is_empty()
        && path.len() <= 512
        && !path.contains(['\\', '\0'])
        && path
            .split('/')
            .all(|part| !part.is_empty() && !part.starts_with('.'))
}

/// Whether the user may write `path`: `memory.md`, `decisions.md` and what is under `notes/`.
#[must_use]
pub fn editable(path: &str) -> bool {
    served(path) && (matches!(path, "memory.md" | "decisions.md") || path.starts_with("notes/"))
}

/// The version of a text: what a write names to say which one it was made from.
#[must_use]
pub fn version(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// One file of an area.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AreaFile {
    /// Relative to the area, `/` separated.
    pub path: String,
    /// Its length in bytes.
    pub size: u64,
    /// Whether the user may write it.
    pub editable: bool,
}

/// What is asked of an area's files (contracts/api.md of #3160).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AreaFilesAsk {
    /// Every served file.
    List,
    /// One file.
    Read {
        /// Which.
        path: String,
    },
    /// Replace one file, if it is still the version `base`.
    Write {
        /// Which.
        path: String,
        /// The whole new text.
        content: String,
        /// The version the text was made from; `None` for a file that must not exist yet.
        base: Option<String>,
    },
}

/// The answer to an [`AreaFilesAsk`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AreaFilesAnswer {
    /// To [`AreaFilesAsk::List`], by path.
    Listed(Vec<AreaFile>),
    /// To [`AreaFilesAsk::Read`].
    File {
        /// The text; `None` for one that is too large or not UTF-8.
        content: Option<String>,
        /// Its version.
        version: String,
        /// Whether the user may write it.
        editable: bool,
    },
    /// The write is stored and committed.
    Written {
        /// The new version.
        version: String,
    },
    /// The file is not the version the write was made from: nothing was written.
    Conflict {
        /// The text there now; `None` when the file is gone, too large or not text.
        content: Option<String>,
        /// Its version; `None` when the file is gone.
        version: Option<String>,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_paths_inside_the_area_with_no_hidden_part_are_served() {
        for path in ["memory.md", "ledger.md", "notes/a.md", "notes/x/y"] {
            assert!(served(path), "{path}");
        }
        for path in [
            "",
            "/etc/passwd",
            "../x",
            "notes/../../x",
            "notes//a",
            "notes/",
            ".git",
            "notes/.keep",
            "a\\b",
            "a\0",
        ] {
            assert!(!served(path), "{path:?}");
        }
    }

    #[test]
    fn the_ledger_and_the_coordinators_identity_are_read_only() {
        for path in ["memory.md", "decisions.md", "notes/a.md"] {
            assert!(editable(path), "{path}");
        }
        for path in [
            "ledger.md",
            "coordinator.toml",
            "other.md",
            "notes",
            "notes/.x",
        ] {
            assert!(!editable(path), "{path}");
        }
    }

    #[test]
    fn a_version_is_the_sha256_of_the_bytes() {
        assert_eq!(
            version(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_ne!(version(b"a"), version(b"b"));
    }
}
