//! What the review use cases share: the location they are asked about, and the web's rows for the
//! daemon's.

use std::path::PathBuf;

use micold_core::platform::client_api::messages::{
    ChangedFile, ChangedFileStatus, DiffLine, DiffLineKind, FileDiff, Hunk,
};
use micold_core::platform::protocol::messages as wire;

use crate::fleet::ask::DaemonHost;
use crate::fleet::directory::{find_location, ApiError};

/// A location of a project, on an open conversation with its daemon.
pub(crate) struct Opened<L> {
    pub(crate) link: L,
    /// The project's path.
    pub(crate) project: PathBuf,
    /// The worktree's directory; `None` for the project root.
    pub(crate) worktree: Option<String>,
}

/// Open `location` (`project#dir`, empty = root); `not_found` for one the daemon's catalog does
/// not list (#2098).
pub(crate) async fn open_location<H: DaemonHost>(
    host: &H,
    daemon: &str,
    project: &str,
    location: &str,
) -> Result<Opened<H::Link>, ApiError> {
    let (link, catalog) = host.open(daemon).await?;
    let (found, dir, _) = find_location(&catalog, project, location)?;
    Ok(Opened {
        link,
        project: found.path.clone(),
        worktree: (!dir.is_empty()).then(|| dir.to_owned()),
    })
}

/// Pull request numbers start at 1: 0 is refused before any daemon is asked.
pub(crate) fn numbered(pr: u64) -> Result<u64, ApiError> {
    match pr {
        0 => Err(ApiError::refused("invalid_input", "pull request 0")),
        number => Ok(number),
    }
}

/// The refusal of a pull request request about the project root, which has no branch to ask about.
pub(crate) fn no_pull_request() -> ApiError {
    ApiError::refused("invalid_input", "the project root has no pull request")
}

/// The web's file diff for the daemon's.
pub(crate) fn web_diff(diff: wire::ChangeFileDiff) -> FileDiff {
    use wire::{ChangeFileDiff, ChangeLineKind};
    match diff {
        ChangeFileDiff::Text { hunks } => FileDiff::Text {
            hunks: hunks
                .into_iter()
                .map(|h| Hunk {
                    old_start: h.old_start,
                    old_len: h.old_len,
                    new_start: h.new_start,
                    new_len: h.new_len,
                    section: h.section,
                    lines: h
                        .lines
                        .into_iter()
                        .map(|l| DiffLine {
                            kind: match l.kind {
                                ChangeLineKind::Context => DiffLineKind::Context,
                                ChangeLineKind::Added => DiffLineKind::Added,
                                ChangeLineKind::Removed => DiffLineKind::Removed,
                            },
                            old: l.old,
                            new: l.new,
                            text: l.text,
                        })
                        .collect(),
                    old_no_newline: h.old_no_newline,
                    new_no_newline: h.new_no_newline,
                })
                .collect(),
        },
        ChangeFileDiff::Binary => FileDiff::Binary,
        ChangeFileDiff::NotUtf8 => FileDiff::NotUtf8,
        ChangeFileDiff::ModeOnly => FileDiff::ModeOnly,
        ChangeFileDiff::TooLarge { added, removed } => FileDiff::TooLarge { added, removed },
    }
}

/// The web's row for one of the daemon's changed files (#2098, #2061 M5e5).
pub(crate) fn web_file(f: wire::ChangedFile) -> ChangedFile {
    use wire::ChangeStatus;
    ChangedFile {
        path: f.path,
        from: f.from,
        status: match f.status {
            ChangeStatus::Added => ChangedFileStatus::Added,
            ChangeStatus::Modified => ChangedFileStatus::Modified,
            ChangeStatus::Deleted => ChangedFileStatus::Deleted,
            ChangeStatus::Renamed => ChangedFileStatus::Renamed,
            ChangeStatus::ModeOnly => ChangedFileStatus::ModeOnly,
        },
        untracked: f.untracked,
        added: f.added,
        removed: f.removed,
        binary: f.binary,
        large: f.large,
    }
}
