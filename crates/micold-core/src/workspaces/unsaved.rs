//! What would be lost with a worker's pod (#2915 FR-018, research R9): what its daemon answers to
//! `CheckUnsavedWork`, bounded. Paths and subjects are data from a repository: shown as text only.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};

use crate::platform::protocol::messages::LossCommit;
use crate::workspaces::worktree::loss::sanitize_entry;

/// How many files of a repository are listed; all are counted.
pub const FILES: usize = 50;
/// How many commits of a repository are listed; all are counted.
pub const COMMITS: usize = 50;
/// How many stashes of a repository are listed; all are counted.
pub const STASHES: usize = 20;
/// How many commit ids that are known to be saved a request may name.
pub const SAVED_IDS: usize = 200;

/// Whether the work could be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ReadState {
    /// Everything was read.
    Read,
    /// It could not be told, which is never "nothing unsaved".
    Unknown,
}

/// Why unsaved work could not be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Why {
    /// Its daemon is not connected.
    Offline,
    /// Its daemon is too old to be asked.
    NotSupported,
    /// There was no answer in time.
    TimedOut,
    /// Git failed, or a repository is not there.
    GitFailed,
}

/// The state of an unsaved file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum FileState {
    /// Tracked, and not as committed.
    Changed,
    /// Not tracked, and not ignored.
    Untracked,
}

/// One unsaved file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct UnsavedFile {
    /// Its path in its worktree.
    pub path: String,
    /// What is unsaved about it.
    pub state: FileState,
}

/// What is unsaved in one repository.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RepositoryUnsaved {
    /// The repository's label in the project.
    pub label: String,
    /// The first [`FILES`] changed or untracked files of all its worktrees.
    pub files: Vec<UnsavedFile>,
    /// How many there are.
    pub files_total: u32,
    /// The newest [`COMMITS`] commits that are on no remote.
    pub commits: Vec<LossCommit>,
    /// How many there are.
    pub commits_total: u32,
    /// The newest [`STASHES`] stashes.
    pub stashes: Vec<String>,
    /// How many there are.
    pub stashes_total: u32,
}

impl RepositoryUnsaved {
    /// The bounded form of what was read in `label`. `commits` is the newest of `commits_total`.
    pub fn bounded(
        label: &str,
        files: Vec<UnsavedFile>,
        commits: Vec<LossCommit>,
        commits_total: u32,
        stashes: Vec<String>,
    ) -> Self {
        let count = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
        Self {
            label: sanitize_entry(label),
            files_total: count(files.len()),
            files: files
                .into_iter()
                .take(FILES)
                .map(|file| UnsavedFile {
                    path: sanitize_entry(&file.path),
                    ..file
                })
                .collect(),
            commits_total: commits_total.max(count(commits.len())),
            commits: commits
                .into_iter()
                .take(COMMITS)
                .map(|commit| LossCommit {
                    short_hash: sanitize_entry(&commit.short_hash),
                    subject: sanitize_entry(&commit.subject),
                })
                .collect(),
            stashes_total: count(stashes.len()),
            stashes: stashes
                .iter()
                .take(STASHES)
                .map(|text| sanitize_entry(text))
                .collect(),
        }
    }

    fn is_empty(&self) -> bool {
        self.files_total == 0 && self.commits_total == 0 && self.stashes_total == 0
    }
}

/// The unsaved work of one worker.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct UnsavedWork {
    /// Whether it could be read.
    pub read: ReadState,
    /// Why it could not; `None` when it was read.
    pub why: Option<Why>,
    /// The repositories that have unsaved work; none when it could not be read.
    pub repositories: Vec<RepositoryUnsaved>,
}

impl UnsavedWork {
    /// Everything was read; repositories with nothing unsaved are left out.
    pub fn read(repositories: Vec<RepositoryUnsaved>) -> Self {
        Self {
            read: ReadState::Read,
            why: None,
            repositories: repositories.into_iter().filter(|r| !r.is_empty()).collect(),
        }
    }

    /// It could not be read.
    pub fn unknown(why: Why) -> Self {
        Self {
            read: ReadState::Unknown,
            why: Some(why),
            repositories: Vec::new(),
        }
    }

    /// Names this content: who confirms its loss sends it back, so that nothing is lost that was
    /// not shown. Whatever is unknown is one content, whyever it is.
    pub fn digest(&self) -> String {
        let shown = match self.read {
            ReadState::Read => serde_json::to_string(&self.repositories).unwrap_or_default(),
            ReadState::Unknown => "unknown".to_owned(),
        };
        let hash = Sha256::digest(shown.as_bytes());
        hash.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    /// Whether everything was read and nothing is unsaved.
    pub fn is_empty(&self) -> bool {
        self.read == ReadState::Read && self.repositories.iter().all(RepositoryUnsaved::is_empty)
    }
}
