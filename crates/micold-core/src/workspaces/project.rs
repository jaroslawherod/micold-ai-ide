//! Pure project domain types.
//!
//! No I/O and no dependency on a GUI crate. The **identity** of a project is its filesystem
//! path; every other field is application-managed metadata (FR-012, FR-021). Rename
//! validation lives here too (added with User Story 4).

use std::path::{Path, PathBuf};

/// Whether a known project's folder currently exists on disk.
///
/// Modeled as an enum (not a bare `bool`) so the shell/selector can render an explicit
/// "unavailable" mark and block activation at the type level (Constitution Principle V).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Availability {
    /// The folder exists and is a directory.
    Available,
    /// The folder was deleted, moved, or renamed since it was added (FR-022).
    Unavailable,
}

/// A folder chosen as a workspace.
///
/// `path` is the stable identity; two entries with the same canonical path are the same
/// project (FR-012). `display_name`, `is_git_repo`, and `availability` are metadata the
/// application manages — a `Project` never owns or modifies its folder's on-disk name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Project {
    /// Canonical, absolute path — the identity of the project.
    pub path: PathBuf,
    /// Application-managed label. Defaults to the folder name (FR-004); renameable
    /// (FR-017); non-empty and non-whitespace (FR-020); not required unique (FR-021).
    pub display_name: String,
    /// Whether the folder was a git repository when last inspected (FR-007). Point-in-time.
    pub is_git_repo: bool,
    /// Whether the folder currently exists on disk (FR-022). Recomputed, never persisted.
    pub availability: Availability,
    /// Set when this project is a coordinator's state area (#2460 FR-017, FR-018): the runtime
    /// registered it, it belongs to no user project, and it is left out of the project identities,
    /// the registry sync and the user's project add, remove and rename. Persisted.
    pub area: Option<CoordinatorAreaTag>,
}

/// The coordinator a state-area project belongs to (#2460, contracts/link-protocol.md).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CoordinatorAreaTag {
    /// The coordinator's id.
    pub coordinator: String,
    /// The coordinator's name, which labels the project.
    pub name: String,
}

/// A single subfolder surfaced while browsing in the selector (directories only).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderEntry {
    /// The folder's display name (its final path component).
    pub name: String,
    /// The folder's absolute path.
    pub path: PathBuf,
    /// Whether this folder is a git repository — drawn with a git icon in the selector
    /// (FR-006). Informational only; any folder may still be chosen (FR-003).
    pub is_git_repo: bool,
}

impl Project {
    /// Create a project from a chosen folder, deriving the default display name from the
    /// path's final component (FR-004). `path` is stored as given — callers pass an
    /// already-canonicalized path (see [`canonicalize_best_effort`]).
    pub fn new(path: PathBuf, is_git_repo: bool, availability: Availability) -> Self {
        let display_name = default_display_name(&path);
        Self {
            path,
            display_name,
            is_git_repo,
            availability,
            area: None,
        }
    }
}

/// The default display name for a folder: its final path component (FR-004). Falls back
/// to the full path string, and finally to a fixed label, so the name is never blank.
pub fn default_display_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| {
            let full = path.to_string_lossy();
            if full.trim().is_empty() {
                "Untitled project".to_string()
            } else {
                full.into_owned()
            }
        })
}

/// Why a proposed rename was rejected (FR-020).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RenameError {
    /// The proposed name was empty.
    Empty,
    /// The proposed name contained only whitespace.
    Whitespace,
}

impl RenameError {
    /// The sentence a rename dialog shows for this rejection.
    pub fn message(self) -> &'static str {
        match self {
            RenameError::Empty => "Name cannot be empty.",
            RenameError::Whitespace => "Name cannot be only whitespace.",
        }
    }
}

/// Validate a proposed display name (FR-020, SC-008). An empty string is rejected as
/// [`RenameError::Empty`]; a non-empty but all-whitespace string as
/// [`RenameError::Whitespace`]. On success the trimmed name is returned, so leading and
/// trailing whitespace is never stored. Pure — no I/O.
pub fn validate_rename(raw: &str) -> Result<String, RenameError> {
    if raw.is_empty() {
        return Err(RenameError::Empty);
    }
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(RenameError::Whitespace);
    }
    Ok(trimmed.to_string())
}

/// Normalize a path to a stable project identity (FR-012): a **purely lexical** normalization
/// that collapses `.` and `..` and drops redundant separators, WITHOUT touching the filesystem.
///
/// This is deliberately filesystem-independent. An earlier version used `std::fs::canonicalize`,
/// but that made identity depend on whether the path currently exists — which is not
/// deterministic across machines (e.g. on a Windows CI runner a synthetic path like `/a`
/// resolves to a real `\\?\D:\a`, silently rewriting it). Lexical normalization still dedupes
/// equivalent spellings (trailing separators, `.`/`..`) reliably on every platform; it does not
/// resolve symlinks (an acceptable trade-off for a stable, testable identity).
///
/// A remote identity (`micold-remote://<daemon><path>`, feature 489) is returned verbatim: the walk
/// below would collapse its `//` and use the local separator, and its path is the host's to judge.
pub fn canonicalize_best_effort(path: &Path) -> PathBuf {
    use std::path::Component;
    if crate::fleet::ssh::RemoteLocation::parse(path).is_some() {
        return path.to_path_buf();
    }
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if matches!(out.components().next_back(), Some(Component::Normal(_))) {
                    out.pop();
                } else {
                    out.push("..");
                }
            }
            other => out.push(other.as_os_str()),
        }
    }
    if out.as_os_str().is_empty() {
        out.push(".");
    }
    out
}

#[cfg(test)]
mod remote_identity_tests {
    use super::*;

    #[test]
    fn a_remote_identity_is_kept_verbatim() {
        let id = Path::new("micold-remote://3/home/u/repo");
        assert_eq!(canonicalize_best_effort(id), id);
        let dotted = Path::new("micold-remote://3/home/u/../repo");
        assert_eq!(
            canonicalize_best_effort(dotted),
            dotted,
            "the host's path is not ours to normalise"
        );
    }

    /// A remote identity is never resolved against the local filesystem: even when the same
    /// relative path exists here, it comes back as typed, not as an absolute local path.
    #[test]
    fn a_remote_identity_is_not_resolved_on_the_local_filesystem() {
        struct Cleanup;
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all("micold-remote:/987654");
                let _ = std::fs::remove_dir("micold-remote:");
            }
        }
        let _cleanup = Cleanup;
        // Windows forbids ':' in a directory name, so the local twin cannot exist there and the
        // identity cannot be resolved against it either.
        let twin = std::fs::create_dir_all("micold-remote:/987654/srv");
        twin.unwrap();
        let id = Path::new("micold-remote://987654/srv");
        assert_eq!(canonicalize_best_effort(id), id);
    }

    #[test]
    fn a_local_path_is_still_normalised() {
        assert_eq!(
            canonicalize_best_effort(Path::new("/a/./b/../c")),
            PathBuf::from("/a/c")
        );
    }
}
