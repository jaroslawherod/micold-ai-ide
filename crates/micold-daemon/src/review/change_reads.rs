//! The web client's changes reads (#2098, contracts/changes-ws.md): the changed files of one
//! location and one file's diff, answered from `micold_core::review`'s git reads. Nothing here
//! writes: every git command goes through the review reads, which pass `GIT_OPTIONAL_LOCKS=0` and
//! only local options.
//!
//! A failure is a [`ChangeRefusal`]: the `OperationError` kind, a stable `detail` code the client
//! translates, and a message for logs.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use micold_core::platform::protocol::envelope::MAX_FRAME_LENGTH;
use micold_core::platform::protocol::messages::{
    ChangeBase, ChangeBaseUnknown, ChangeFileDiff, ChangeHunk, ChangeLine, ChangeLineKind,
    ChangeStatus, ChangedFile, ErrorKind, FileChangeId, OperationResult, CHANGE_LIST_CAP,
};
use micold_core::review::base::{Base, BaseUnavailable, ReviewScope, Toggles};
use micold_core::review::changes::{self, ChangeKind, Content};
use micold_core::review::diff::{self, FileDiff, LineKind};
use micold_core::review::RelPath;
use micold_core::workspaces::git::GitCli;

use crate::platform::state::DaemonState;

/// Why a changes read was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangeRefusal {
    /// `NotFound` for a project or worktree the daemon does not know, `Refused` for the rest.
    pub kind: ErrorKind,
    /// `not_a_repository`, `git_failed`, `invalid_path`, `diff_too_large` or `worktree_dir_gone` (empty for
    /// `NotFound`).
    pub code: &'static str,
    /// What happened, for logs.
    pub message: String,
}

impl ChangeRefusal {
    fn refused(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            kind: ErrorKind::Refused,
            code,
            message: message.into(),
        }
    }

    fn not_found(message: &str) -> Self {
        Self {
            kind: ErrorKind::NotFound,
            code: "",
            message: message.into(),
        }
    }

    /// A git read that failed: `not_a_repository` when git says so, else `git_failed`.
    fn git(error: &io::Error) -> Self {
        if error
            .to_string()
            .to_lowercase()
            .contains("not a git repository")
        {
            Self::refused("not_a_repository", "not a git repository")
        } else {
            Self::refused("git_failed", error.to_string())
        }
    }
}

/// The changed files of `worktree` (the project root for `None`) of `project`, answered as
/// [`OperationResult::ChangeList`].
pub async fn list_changes(
    state: &Arc<DaemonState>,
    project: PathBuf,
    worktree: Option<String>,
) -> Result<OperationResult, ChangeRefusal> {
    let (dir, branch) = resolve(state, &project, worktree.as_deref())?;
    let root = worktree.is_none();
    blocking(move || list_changes_at(&dir, branch, root)).await
}

/// The diff of `path` in `worktree` (the project root for `None`) of `project`, answered as
/// [`OperationResult::ChangeDiff`].
pub async fn file_diff(
    state: &Arc<DaemonState>,
    project: PathBuf,
    worktree: Option<String>,
    path: String,
    from: Option<String>,
    force_large: bool,
) -> Result<OperationResult, ChangeRefusal> {
    let (dir, _) = resolve(state, &project, worktree.as_deref())?;
    let root = worktree.is_none();
    blocking(move || file_diff_at(&dir, root, &path, from.as_deref(), force_large)).await
}

async fn blocking<T: Send + 'static>(
    read: impl FnOnce() -> Result<T, ChangeRefusal> + Send + 'static,
) -> Result<T, ChangeRefusal> {
    tokio::task::spawn_blocking(read)
        .await
        .unwrap_or_else(|e| Err(ChangeRefusal::refused("git_failed", e.to_string())))
}

/// The directory of the location and, for a worktree, its branch from the catalog; the root's
/// branch is read from git.
fn resolve(
    state: &DaemonState,
    project: &Path,
    worktree: Option<&str>,
) -> Result<(PathBuf, Option<String>), ChangeRefusal> {
    match state.project_repo(project) {
        None => return Err(ChangeRefusal::not_found("unknown project")),
        Some((_, false)) => {
            return Err(ChangeRefusal::refused(
                "not_a_repository",
                "project is not a git repository",
            ))
        }
        Some((_, true)) => {}
    }
    let (dir, branch) = state
        .change_location(project, worktree)
        .ok_or_else(|| ChangeRefusal::not_found("unknown worktree"))?;
    if !dir.is_dir() {
        return Err(ChangeRefusal::refused(
            "worktree_dir_gone",
            format!("{} is gone", dir.display()),
        ));
    }
    Ok((dir, branch))
}

/// What the location is compared with: `HEAD` for the root and for a repository with no commit,
/// else the merge-base with the default branch (or why there is none).
fn scope_of(git: &GitCli, dir: &Path, root: bool) -> ReviewScope {
    if root || !git.has_head(dir) {
        ReviewScope::RootUncommitted
    } else {
        ReviewScope::Worktree {
            base: git.review_base(dir),
        }
    }
}

/// [`list_changes`] on a directory: the header and the rows from one set of reads (FR-002).
/// `branch` is the catalog's; the root's and a missing one are read from git.
pub fn list_changes_at(
    dir: &Path,
    branch: Option<String>,
    root: bool,
) -> Result<OperationResult, ChangeRefusal> {
    let git = GitCli::new();
    let scope = scope_of(&git, dir, root);
    let (base, counts) = match &scope {
        ReviewScope::RootUncommitted => (ChangeBase::Head, None),
        ReviewScope::Worktree {
            base: Base::MergeBase { branch, .. },
        } => {
            let counts = git
                .ahead_behind(dir, branch)
                .map_err(|e| ChangeRefusal::git(&e))?;
            (
                ChangeBase::MergeBase {
                    branch: branch.clone(),
                },
                Some(counts),
            )
        }
        ReviewScope::Worktree {
            base: Base::Unavailable(why),
        } => (
            ChangeBase::Unknown {
                reason: match why {
                    BaseUnavailable::NoDefaultBranch => ChangeBaseUnknown::NoDefaultBranch,
                    BaseUnavailable::NoCommonHistory => ChangeBaseUnknown::NoCommonHistory,
                },
            },
            None,
        ),
    };
    let list = git
        .change_list(dir, scope, Toggles::default())
        .map_err(|e| ChangeRefusal::git(&e))?;
    let (files, total, omitted) = map_files(list.files);
    Ok(OperationResult::ChangeList {
        branch: branch.or_else(|| git.checked_out_branch(dir)),
        base,
        ahead: counts.map(|(ahead, _)| ahead),
        behind: counts.map(|(_, behind)| behind),
        files,
        total,
        omitted,
    })
}

/// The change id of every changed file of `worktree` (the project root for `None`) of
/// `project`, answered as [`OperationResult::ChangeIds`] (#2061 M5e3).
pub async fn change_ids(
    state: &Arc<DaemonState>,
    project: PathBuf,
    worktree: Option<String>,
) -> Result<OperationResult, ChangeRefusal> {
    let (dir, _) = resolve(state, &project, worktree.as_deref())?;
    let root = worktree.is_none();
    blocking(move || change_ids_at(&dir, root)).await
}

/// [`change_ids`] on a directory: the whole change over the scope [`list_changes_at`] uses,
/// sorted by path; a file whose id git could not read is left out.
pub fn change_ids_at(dir: &Path, root: bool) -> Result<OperationResult, ChangeRefusal> {
    let git = GitCli::new();
    let scope = scope_of(&git, dir, root);
    let whole = git
        .whole_change(dir, &scope)
        .map_err(|e| ChangeRefusal::git(&e))?;
    let ids = whole
        .files
        .into_iter()
        .filter_map(|(path, file)| {
            file.id.map(|change| FileChangeId {
                path: path.as_str().to_owned(),
                change,
            })
        })
        .collect();
    Ok(OperationResult::ChangeIds { ids })
}

/// The most a forced diff may weigh on the wire: half a frame ([`MAX_FRAME_LENGTH`]), so the
/// answer always encodes and a huge file cannot drop the connection (review A M1a F1).
pub(crate) const DIFF_WIRE_BUDGET: usize = MAX_FRAME_LENGTH / 2;

/// What a line adds to the wire beyond its text: kind, two line numbers and the length.
const LINE_WIRE_OVERHEAD: usize = 8;

/// [`file_diff`] on a directory.
pub fn file_diff_at(
    dir: &Path,
    root: bool,
    path: &str,
    from: Option<&str>,
    force_large: bool,
) -> Result<OperationResult, ChangeRefusal> {
    let invalid = |what: &str| ChangeRefusal::refused("invalid_path", format!("invalid {what}"));
    let path = RelPath::from_wire(path).ok_or_else(|| invalid("path"))?;
    let from = from
        .map(|from| RelPath::from_wire(from).ok_or_else(|| invalid("old path")))
        .transpose()?;
    if force_large && exceeds_budget(&dir.join(path.as_str())) {
        return Err(too_large());
    }
    let git = GitCli::new();
    let scope = scope_of(&git, dir, root);
    let loaded = git
        .diff_only(
            dir,
            &scope,
            Toggles::default(),
            &path,
            from.as_ref(),
            force_large,
        )
        .map_err(|e| ChangeRefusal::git(&e))?;
    let diff = map_diff(loaded.diff);
    if wire_weight(&diff) > DIFF_WIRE_BUDGET {
        return Err(too_large());
    }
    Ok(OperationResult::ChangeDiff { diff })
}

fn too_large() -> ChangeRefusal {
    ChangeRefusal::refused("diff_too_large", "the diff is too large to send")
}

/// Whether the working-tree file at `full` is a regular file over the wire budget, so it is
/// refused before anything reads it.
fn exceeds_budget(full: &Path) -> bool {
    std::fs::symlink_metadata(full).is_ok_and(|m| {
        m.is_file() && usize::try_from(m.len()).map_or(true, |n| n > DIFF_WIRE_BUDGET)
    })
}

/// The bytes a diff's lines take on the wire, estimated from their text.
pub(crate) fn wire_weight(diff: &ChangeFileDiff) -> usize {
    match diff {
        ChangeFileDiff::Text { hunks } => hunks
            .iter()
            .flat_map(|h| &h.lines)
            .map(|l| l.text.len() + LINE_WIRE_OVERHEAD)
            .sum(),
        _ => 0,
    }
}

/// The rows for the wire: sorted by path, at most [`CHANGE_LIST_CAP`], with the total and the
/// number left out.
pub(crate) fn map_files(mut files: Vec<changes::ChangedFile>) -> (Vec<ChangedFile>, u32, u32) {
    files.sort_by(|a, b| a.path.cmp(&b.path));
    let total = files.len();
    files.truncate(CHANGE_LIST_CAP);
    let omitted = total - files.len();
    let rows = files.into_iter().map(map_file).collect();
    (
        rows,
        u32::try_from(total).unwrap_or(u32::MAX),
        u32::try_from(omitted).unwrap_or(u32::MAX),
    )
}

fn map_file(file: changes::ChangedFile) -> ChangedFile {
    let (status, from, untracked) = match file.kind {
        ChangeKind::Added => (ChangeStatus::Added, None, false),
        ChangeKind::Modified => (ChangeStatus::Modified, None, false),
        ChangeKind::Deleted => (ChangeStatus::Deleted, None, false),
        ChangeKind::Renamed { from } => (ChangeStatus::Renamed, Some(from.to_string()), false),
        ChangeKind::ModeOnly => (ChangeStatus::ModeOnly, None, false),
        ChangeKind::Untracked => (ChangeStatus::Added, None, true),
    };
    ChangedFile {
        path: file.path.to_string(),
        from,
        status,
        untracked,
        added: file.added,
        removed: file.removed,
        binary: file.content != Content::Text,
        large: file.large,
    }
}

pub(crate) fn map_diff(diff: FileDiff) -> ChangeFileDiff {
    match diff {
        FileDiff::Text(hunks) => ChangeFileDiff::Text {
            hunks: hunks.into_iter().map(map_hunk).collect(),
        },
        FileDiff::Binary => ChangeFileDiff::Binary,
        FileDiff::NotUtf8 => ChangeFileDiff::NotUtf8,
        FileDiff::ModeOnly => ChangeFileDiff::ModeOnly,
        FileDiff::TooLarge { added, removed } => ChangeFileDiff::TooLarge { added, removed },
    }
}

fn map_hunk(hunk: diff::Hunk) -> ChangeHunk {
    ChangeHunk {
        old_start: hunk.old_start,
        old_len: hunk.old_len,
        new_start: hunk.new_start,
        new_len: hunk.new_len,
        section: hunk.section,
        lines: hunk
            .lines
            .into_iter()
            .map(|line| ChangeLine {
                kind: match line.kind {
                    LineKind::Context => ChangeLineKind::Context,
                    LineKind::Added => ChangeLineKind::Added,
                    LineKind::Removed => ChangeLineKind::Removed,
                },
                old: line.old,
                new: line.new,
                text: line.text,
            })
            .collect(),
        old_no_newline: hunk.old_no_newline,
        new_no_newline: hunk.new_no_newline,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use micold_core::review::changes::{ChangeIdentity, Origin};
    use micold_core::review::limits;
    use sha2::{Digest, Sha256};
    use std::process::Command;
    use std::time::{Duration, Instant};

    fn git(dir: &Path, args: &[&str]) -> String {
        let out = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(["-c", "protocol.file.allow=always"])
            .args(args)
            .output()
            .expect("git runs");
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).trim().to_owned()
    }

    fn init(dir: &Path) {
        git(dir, &["init", "-q", "-b", "main"]);
        for (key, value) in [
            ("user.email", "t@t.test"),
            ("user.name", "t"),
            ("commit.gpgsign", "false"),
            ("core.autocrlf", "false"),
        ] {
            git(dir, &["config", key, value]);
        }
    }

    fn write(dir: &Path, path: &str, bytes: impl AsRef<[u8]>) {
        let file = dir.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, bytes).unwrap();
    }

    fn commit(dir: &Path, message: &str) {
        git(dir, &["add", "-A"]);
        git(dir, &["commit", "-q", "-m", message]);
    }

    /// A repository on `main` with files, and a worktree `wt` on `feature` one commit ahead.
    struct Fixture {
        _tmp: tempfile::TempDir,
        root: PathBuf,
        wt: PathBuf,
    }

    fn fixture() -> Fixture {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("repo");
        std::fs::create_dir(&root).unwrap();
        init(&root);
        write(&root, "a.rs", "fn a() {}\n");
        write(&root, "b.rs", "fn b() {}\nline2\n");
        write(&root, "gone.rs", "bye\nbye\n");
        write(&root, "old.rs", "one\ntwo\nthree\nfour\nfive\n");
        write(&root, "bin.dat", [0u8, 1, 2, 3]);
        write(&root, "sp ace/ü ñ.txt", "x\n");
        commit(&root, "base");
        let wt = tmp.path().join("wt");
        git(
            &root,
            &[
                "worktree",
                "add",
                "-q",
                "-b",
                "feature",
                wt.to_str().unwrap(),
            ],
        );
        // Committed on the branch.
        write(&wt, "a.rs", "fn a() { committed(); }\n");
        git(&wt, &["mv", "old.rs", "new.rs"]);
        commit(&wt, "feature");
        // Uncommitted.
        write(&wt, "b.rs", "fn b() {}\nline2\nline3\n");
        std::fs::remove_file(wt.join("gone.rs")).unwrap();
        write(&wt, "bin.dat", [9u8, 0, 0, 7]);
        write(&wt, "sp ace/ü ñ.txt", "x\ny\n");
        // Untracked.
        write(&wt, "fresh.txt", "new\nfile\n");
        write(&wt, "dir with space/n.txt", "n\n");
        Fixture {
            _tmp: tmp,
            root,
            wt,
        }
    }

    fn list(dir: &Path, root: bool) -> OperationResult {
        list_changes_at(dir, None, root).unwrap()
    }

    fn rows(result: &OperationResult) -> &[ChangedFile] {
        match result {
            OperationResult::ChangeList { files, .. } => files,
            other => panic!("not a change list: {other:?}"),
        }
    }

    fn core_row(path: &str, kind: ChangeKind) -> changes::ChangedFile {
        changes::ChangedFile {
            path: RelPath::from_wire(path).unwrap(),
            kind,
            content: Content::Text,
            added: 2,
            removed: 1,
            large: false,
            origin: Origin::Both,
            identity: ChangeIdentity::default(),
        }
    }

    #[test]
    fn core_kinds_map_one_to_one_untracked_to_added_and_mode_only_to_mode_only() {
        let from = RelPath::from_wire("old.rs").unwrap();
        let (files, total, omitted) = map_files(vec![
            core_row("e.rs", ChangeKind::Untracked),
            core_row("d.rs", ChangeKind::ModeOnly),
            core_row("c.rs", ChangeKind::Renamed { from }),
            core_row("b.rs", ChangeKind::Deleted),
            core_row("a2.rs", ChangeKind::Modified),
            core_row("a1.rs", ChangeKind::Added),
        ]);
        let got: Vec<_> = files
            .iter()
            .map(|f| (f.path.as_str(), f.status, f.untracked, f.from.as_deref()))
            .collect();
        assert_eq!(
            got,
            vec![
                ("a1.rs", ChangeStatus::Added, false, None),
                ("a2.rs", ChangeStatus::Modified, false, None),
                ("b.rs", ChangeStatus::Deleted, false, None),
                ("c.rs", ChangeStatus::Renamed, false, Some("old.rs")),
                ("d.rs", ChangeStatus::ModeOnly, false, None),
                ("e.rs", ChangeStatus::Added, true, None),
            ]
        );
        assert_eq!((total, omitted), (6, 0));
    }

    #[test]
    fn a_binary_or_non_utf8_row_is_binary_and_counts_carry_over() {
        let mut row = core_row("x.bin", ChangeKind::Modified);
        row.content = Content::NotUtf8;
        row.large = true;
        let (files, ..) = map_files(vec![row]);
        assert!(files[0].binary && files[0].large);
        assert_eq!((files[0].added, files[0].removed), (2, 1));
    }

    #[test]
    fn more_than_the_cap_keeps_the_first_thousand_by_path_and_counts_the_rest() {
        let rows = (0..1005)
            .rev()
            .map(|n| core_row(&format!("f{n:04}.rs"), ChangeKind::Added))
            .collect();
        let (files, total, omitted) = map_files(rows);
        assert_eq!((files.len(), total, omitted), (1000, 1005, 5));
        assert_eq!(files[0].path, "f0000.rs");
        assert_eq!(files[999].path, "f0999.rs");
    }

    #[test]
    fn a_worktree_lists_committed_uncommitted_and_untracked_files_like_git_does() {
        let f = fixture();
        let result = list_changes_at(&f.wt, Some("feature".into()), false).unwrap();
        let OperationResult::ChangeList {
            branch,
            base,
            ahead,
            behind,
            files,
            total,
            omitted,
        } = &result
        else {
            panic!("{result:?}");
        };
        assert_eq!(branch.as_deref(), Some("feature"));
        assert_eq!(
            base,
            &ChangeBase::MergeBase {
                branch: "main".into()
            }
        );
        assert_eq!((*ahead, *behind), (Some(1), Some(0)));
        assert_eq!((*total as usize, *omitted), (files.len(), 0));

        // SC-003: the same paths as `git diff --name-only <base>` plus the untracked ones, and
        // the counts of `git diff --numstat <base>` row for row.
        let merge_base = git(&f.wt, &["merge-base", "HEAD", "main"]);
        let tracked = git(&f.wt, &["diff", "--name-only", "-z", &merge_base]);
        let untracked = git(&f.wt, &["ls-files", "-z", "--others", "--exclude-standard"]);
        let mut expected: Vec<&str> = tracked
            .split('\0')
            .chain(untracked.split('\0'))
            .filter(|p| !p.is_empty())
            .collect();
        expected.sort_unstable();
        let listed: Vec<&str> = files.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(listed, expected);

        let numstat = git(
            &f.wt,
            &[
                "-c",
                "core.quotepath=false",
                "diff",
                "--numstat",
                "--no-renames",
                &merge_base,
            ],
        );
        for line in numstat.lines() {
            let mut parts = line.splitn(3, '\t');
            let (added, removed, path) = (
                parts.next().unwrap(),
                parts.next().unwrap(),
                parts.next().unwrap(),
            );
            let Some(row) = files.iter().find(|f| f.path == path) else {
                // git's rename-less numstat lists the old path of the rename that the row folds.
                assert_eq!(path, "old.rs");
                continue;
            };
            if row.status == ChangeStatus::Renamed {
                continue;
            }
            if added == "-" {
                assert!(row.binary, "{path}");
            } else {
                assert_eq!(
                    (row.added, row.removed),
                    (added.parse().unwrap(), removed.parse().unwrap()),
                    "{path}"
                );
            }
        }
        let status = |path: &str| files.iter().find(|f| f.path == path).unwrap();
        assert_eq!(status("new.rs").status, ChangeStatus::Renamed);
        assert_eq!(status("new.rs").from.as_deref(), Some("old.rs"));
        assert_eq!(status("gone.rs").status, ChangeStatus::Deleted);
        assert_eq!(status("a.rs").status, ChangeStatus::Modified);
        assert!(status("bin.dat").binary);
        assert!(status("fresh.txt").untracked);
        assert_eq!(status("fresh.txt").status, ChangeStatus::Added);
        assert_eq!(status("fresh.txt").added, 2);
        assert!(status("dir with space/n.txt").untracked);
        assert_eq!(status("sp ace/ü ñ.txt").added, 1);
    }

    fn ids(dir: &Path, root: bool) -> Vec<(String, String)> {
        match change_ids_at(dir, root).unwrap() {
            OperationResult::ChangeIds { ids } => ids
                .into_iter()
                .map(|f| (f.path, f.change.to_string()))
                .collect(),
            other => panic!("not change ids: {other:?}"),
        }
    }

    #[test]
    fn change_ids_cover_every_changed_file_sorted_and_move_when_a_file_changes() {
        let f = fixture();
        let before = ids(&f.wt, false);
        let paths: Vec<&str> = before.iter().map(|(p, _)| p.as_str()).collect();
        for want in ["a.rs", "b.rs", "fresh.txt", "new.rs", "gone.rs"] {
            assert!(paths.contains(&want), "{want} missing from {paths:?}");
        }
        let mut sorted = paths.clone();
        sorted.sort_unstable();
        assert_eq!(paths, sorted);
        write(&f.wt, "b.rs", "fn b() {}\nchanged\n");
        let after = ids(&f.wt, false);
        let id = |list: &[(String, String)], p: &str| {
            list.iter().find(|(q, _)| q == p).map(|(_, id)| id.clone())
        };
        assert_ne!(id(&before, "b.rs"), id(&after, "b.rs"));
        assert_eq!(id(&before, "a.rs"), id(&after, "a.rs"));
    }

    #[test]
    fn the_project_roots_change_ids_are_its_uncommitted_files() {
        let f = fixture();
        assert!(ids(&f.root, true).is_empty());
        write(&f.root, "a.rs", "fn a() { edited(); }\n");
        let got = ids(&f.root, true);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].0, "a.rs");
    }

    #[test]
    fn the_branch_comes_from_git_when_the_catalog_has_none() {
        let f = fixture();
        let OperationResult::ChangeList { branch, .. } = list(&f.wt, false) else {
            panic!()
        };
        assert_eq!(branch.as_deref(), Some("feature"));
    }

    #[test]
    fn the_project_root_lists_uncommitted_changes_against_head_with_no_base() {
        let f = fixture();
        write(&f.root, "a.rs", "fn a() { edited(); }\n");
        write(&f.root, "loose.txt", "x\n");
        let result = list(&f.root, true);
        let OperationResult::ChangeList {
            branch,
            base,
            ahead,
            behind,
            ..
        } = &result
        else {
            panic!()
        };
        assert_eq!(branch.as_deref(), Some("main"));
        assert_eq!(base, &ChangeBase::Head);
        assert_eq!((*ahead, *behind), (None, None));
        let paths: Vec<_> = rows(&result).iter().map(|f| f.path.as_str()).collect();
        assert_eq!(paths, ["a.rs", "loose.txt"]);
    }

    #[test]
    fn a_clean_worktree_has_no_rows() {
        let f = fixture();
        git(&f.wt, &["add", "-A"]);
        git(&f.wt, &["commit", "-q", "-m", "all"]);
        git(&f.wt, &["reset", "-q", "--hard", "main"]);
        let result = list(&f.wt, false);
        assert!(rows(&result).is_empty());
    }

    #[test]
    fn a_repository_with_no_commit_answers_base_head_with_staged_and_untracked_files() {
        let tmp = tempfile::tempdir().unwrap();
        init(tmp.path());
        write(tmp.path(), "staged.txt", "s\n");
        git(tmp.path(), &["add", "staged.txt"]);
        write(tmp.path(), "loose.txt", "l\n");
        for root in [true, false] {
            let result = list(tmp.path(), root);
            let OperationResult::ChangeList { base, ahead, .. } = &result else {
                panic!()
            };
            assert_eq!((base, ahead), (&ChangeBase::Head, &None), "root {root}");
            let paths: Vec<_> = rows(&result).iter().map(|f| f.path.as_str()).collect();
            assert_eq!(paths, ["loose.txt", "staged.txt"], "root {root}");
        }
    }

    #[test]
    fn a_worktree_with_no_default_branch_says_the_base_is_unknown_and_lists_against_head() {
        let tmp = tempfile::tempdir().unwrap();
        init(tmp.path());
        git(tmp.path(), &["checkout", "-q", "-b", "trunk"]);
        write(tmp.path(), "a.txt", "a\n");
        commit(tmp.path(), "one");
        write(tmp.path(), "a.txt", "a\nb\n");
        let result = list(tmp.path(), false);
        let OperationResult::ChangeList { base, ahead, .. } = &result else {
            panic!()
        };
        assert_eq!(
            base,
            &ChangeBase::Unknown {
                reason: ChangeBaseUnknown::NoDefaultBranch
            }
        );
        assert_eq!(ahead, &None);
        assert_eq!(rows(&result).len(), 1);
    }

    #[test]
    fn a_symlink_and_a_submodule_are_listed() {
        let f = fixture();
        let other = f._tmp.path().join("other");
        std::fs::create_dir(&other).unwrap();
        init(&other);
        write(&other, "x.txt", "x\n");
        commit(&other, "x");
        git(
            &f.wt,
            &["submodule", "add", "-q", other.to_str().unwrap(), "sub"],
        );
        #[cfg(unix)]
        std::os::unix::fs::symlink("a.rs", f.wt.join("link")).unwrap();
        let result = list(&f.wt, false);
        let files = rows(&result);
        assert!(files.iter().any(|f| f.path == "sub"), "{files:?}");
        #[cfg(unix)]
        assert!(files.iter().any(|f| f.path == "link" && f.untracked));
    }

    #[test]
    fn five_hundred_changed_files_list_within_three_seconds() {
        let f = fixture();
        for n in 0..250 {
            write(&f.wt, &format!("many/new{n:03}.txt"), "n\n");
            write(&f.wt, &format!("many/mod{n:03}.txt"), "m\n");
        }
        git(&f.wt, &["add", "-A"]);
        git(&f.wt, &["commit", "-q", "-m", "many"]);
        for n in 0..250 {
            write(&f.wt, &format!("many/mod{n:03}.txt"), "m\nm2\n");
            write(&f.wt, &format!("many/extra{n:03}.txt"), "e\n");
        }
        let started = Instant::now();
        let result = list(&f.wt, false);
        assert!(started.elapsed() < Duration::from_secs(3), "SC-001");
        assert!(rows(&result).len() >= 500);
    }

    fn diff_of(
        dir: &Path,
        root: bool,
        path: &str,
        from: Option<&str>,
        force: bool,
    ) -> ChangeFileDiff {
        match file_diff_at(dir, root, path, from, force).unwrap() {
            OperationResult::ChangeDiff { diff } => diff,
            other => panic!("{other:?}"),
        }
    }

    fn hunks(diff: ChangeFileDiff) -> Vec<ChangeHunk> {
        match diff {
            ChangeFileDiff::Text { hunks } => hunks,
            other => panic!("not text: {other:?}"),
        }
    }

    fn lines_of(hunks: &[ChangeHunk], kind: ChangeLineKind) -> Vec<&str> {
        hunks
            .iter()
            .flat_map(|h| &h.lines)
            .filter(|l| l.kind == kind)
            .map(|l| l.text.as_str())
            .collect()
    }

    #[test]
    fn a_modified_file_maps_to_hunks_with_numbered_lines() {
        let f = fixture();
        let hunks = hunks(diff_of(&f.wt, false, "b.rs", None, false));
        assert_eq!(lines_of(&hunks, ChangeLineKind::Added), ["line3"]);
        let added = hunks[0]
            .lines
            .iter()
            .find(|l| l.kind == ChangeLineKind::Added)
            .unwrap();
        assert_eq!((added.old, added.new), (None, Some(3)));
        assert_eq!(hunks[0].new_start, 1);
    }

    #[test]
    fn an_untracked_file_is_all_added_lines() {
        let f = fixture();
        let hunks = hunks(diff_of(&f.wt, false, "fresh.txt", None, false));
        assert_eq!(lines_of(&hunks, ChangeLineKind::Added), ["new", "file"]);
        assert!(lines_of(&hunks, ChangeLineKind::Removed).is_empty());
    }

    #[test]
    fn a_rename_diffs_against_the_old_path() {
        let f = fixture();
        git(&f.wt, &["add", "-A"]);
        write(&f.wt, "new.rs", "one\ntwo\nTHREE\nfour\nfive\n");
        let hunks = hunks(diff_of(&f.wt, false, "new.rs", Some("old.rs"), false));
        assert_eq!(lines_of(&hunks, ChangeLineKind::Removed), ["three"]);
        assert_eq!(lines_of(&hunks, ChangeLineKind::Added), ["THREE"]);
    }

    #[test]
    fn binary_not_utf8_and_mode_only_files_have_their_own_kinds() {
        let f = fixture();
        assert_eq!(
            diff_of(&f.wt, false, "bin.dat", None, false),
            ChangeFileDiff::Binary
        );
        write(&f.wt, "latin.txt", [b'a', 0xE9, b'\n']);
        assert_eq!(
            diff_of(&f.wt, false, "latin.txt", None, false),
            ChangeFileDiff::NotUtf8
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let path = f.wt.join("a.rs");
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
            git(&f.wt, &["checkout", "-q", "main", "--", "a.rs"]);
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
            assert_eq!(
                diff_of(&f.wt, false, "a.rs", None, false),
                ChangeFileDiff::ModeOnly
            );
        }
    }

    #[test]
    fn a_too_large_diff_is_sent_only_when_forced() {
        let f = fixture();
        let lines = limits::MAX_CHANGED_LINES + 10;
        write(&f.wt, "big.txt", "x\n".repeat(lines as usize));
        let started = Instant::now();
        assert_eq!(
            diff_of(&f.wt, false, "big.txt", None, false),
            ChangeFileDiff::TooLarge {
                added: lines,
                removed: 0
            }
        );
        let forced = hunks(diff_of(&f.wt, false, "big.txt", None, true));
        assert_eq!(
            lines_of(&forced, ChangeLineKind::Added).len(),
            lines as usize
        );
        assert!(started.elapsed() < Duration::from_secs(2), "SC-002");
        // A tracked file over the limits too.
        write(&f.wt, "b.rs", "y\n".repeat(lines as usize));
        assert!(matches!(
            diff_of(&f.wt, false, "b.rs", None, false),
            ChangeFileDiff::TooLarge { .. }
        ));
    }

    #[test]
    fn a_forced_diff_over_the_frame_budget_is_refused_not_sent() {
        let f = fixture();
        write(&f.wt, "huge.txt", "x\n".repeat(DIFF_WIRE_BUDGET / 2 + 1));
        let refusal = file_diff_at(&f.wt, false, "huge.txt", None, true).unwrap_err();
        assert_eq!(
            (refusal.kind, refusal.code),
            (ErrorKind::Refused, "diff_too_large")
        );
        // A tracked file whose diff is too big is refused the same way.
        write(&f.wt, "b.rs", "y\n".repeat(DIFF_WIRE_BUDGET));
        let refusal = file_diff_at(&f.wt, false, "b.rs", None, true).unwrap_err();
        assert_eq!(refusal.code, "diff_too_large");
    }

    #[test]
    fn a_forced_diff_is_refused_just_over_the_wire_budget_and_answered_just_under() {
        let f = fixture();
        // Each "x\n" line weighs one byte of text plus the overhead on the wire, but only two
        // bytes on disk, so the file passes the pre-read size guard and the weight decides.
        let per_line = 1 + LINE_WIRE_OVERHEAD;
        let over = MAX_FRAME_LENGTH / 2 / per_line + 1;
        write(&f.wt, "over.txt", "x\n".repeat(over));
        let refusal = file_diff_at(&f.wt, false, "over.txt", None, true).unwrap_err();
        assert_eq!(refusal.code, "diff_too_large");
        write(&f.wt, "under.txt", "x\n".repeat(over - 1));
        let answer = file_diff_at(&f.wt, false, "under.txt", None, true).unwrap();
        let encoded = postcard::to_stdvec(&answer).unwrap();
        assert!(encoded.len() <= MAX_FRAME_LENGTH, "{}", encoded.len());
    }

    #[cfg(unix)]
    #[test]
    fn an_ignored_fifo_or_large_ignored_file_is_answered_without_reading_it() {
        let f = fixture();
        write(&f.wt, ".gitignore", "pipe\nbig.bin\n");
        commit(&f.wt, "ignore");
        let made = Command::new("mkfifo").arg(f.wt.join("pipe")).status();
        assert!(made.unwrap().success());
        write(&f.wt, "big.bin", vec![b'a'; 3 * 1024 * 1024]);
        let wt = f.wt.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send((
                file_diff_at(&wt, false, "pipe", None, true),
                file_diff_at(&wt, false, "big.bin", None, true),
            ));
        });
        let (pipe, big) = rx
            .recv_timeout(Duration::from_secs(10))
            .expect("an ignored FIFO does not block the read");
        assert_eq!(hunks(unwrap_diff(pipe)), vec![]);
        assert_eq!(hunks(unwrap_diff(big)), vec![]);
    }

    fn unwrap_diff(result: Result<OperationResult, ChangeRefusal>) -> ChangeFileDiff {
        match result.expect("answered") {
            OperationResult::ChangeDiff { diff } => diff,
            other => panic!("not a diff: {other:?}"),
        }
    }

    #[test]
    fn space_and_non_ascii_paths_diff() {
        let f = fixture();
        let hunks = hunks(diff_of(&f.wt, false, "sp ace/ü ñ.txt", None, false));
        assert_eq!(lines_of(&hunks, ChangeLineKind::Added), ["y"]);
        let hunks = super::tests::hunks(diff_of(&f.wt, false, "dir with space/n.txt", None, false));
        assert_eq!(lines_of(&hunks, ChangeLineKind::Added), ["n"]);
    }

    #[cfg(unix)]
    #[test]
    fn a_symlink_and_a_submodule_diff_without_error() {
        let f = fixture();
        std::os::unix::fs::symlink("a.rs", f.wt.join("link")).unwrap();
        let link = hunks(unwrap_diff(file_diff_at(&f.wt, false, "link", None, false)));
        assert_eq!(lines_of(&link, ChangeLineKind::Added), ["a.rs"]);
        let other = f._tmp.path().join("other");
        std::fs::create_dir(&other).unwrap();
        init(&other);
        write(&other, "x.txt", "x\n");
        commit(&other, "x");
        let commit_id = git(&other, &["rev-parse", "HEAD"]);
        git(
            &f.wt,
            &["submodule", "add", "-q", other.to_str().unwrap(), "sub"],
        );
        let sub = hunks(unwrap_diff(file_diff_at(&f.wt, false, "sub", None, false)));
        assert_eq!(
            lines_of(&sub, ChangeLineKind::Added),
            [format!("Subproject commit {commit_id}")]
        );
    }

    #[test]
    fn a_path_outside_the_change_set_is_a_text_diff_with_no_hunks() {
        let f = fixture();
        write(&f.wt, "fresh.txt", "new\nfile\n");
        assert_eq!(
            hunks(diff_of(&f.wt, false, "no_such_file.rs", None, false)),
            vec![]
        );
    }

    #[test]
    fn a_staged_and_an_untracked_file_diff_with_no_commit() {
        let tmp = tempfile::tempdir().unwrap();
        init(tmp.path());
        write(tmp.path(), "staged.txt", "s\n");
        git(tmp.path(), &["add", "staged.txt"]);
        write(tmp.path(), "loose.txt", "l\n");
        for path in ["staged.txt", "loose.txt"] {
            let hunks = hunks(diff_of(tmp.path(), true, path, None, false));
            assert_eq!(lines_of(&hunks, ChangeLineKind::Added).len(), 1, "{path}");
        }
    }

    #[test]
    fn an_absolute_or_parent_path_is_refused_as_invalid() {
        let f = fixture();
        for path in ["/etc/passwd", "../x", "a/../../x", "", "a//b"] {
            let refusal = file_diff_at(&f.wt, false, path, None, false).unwrap_err();
            assert_eq!(
                (refusal.kind, refusal.code),
                (ErrorKind::Refused, "invalid_path")
            );
        }
        let refusal = file_diff_at(&f.wt, false, "a.rs", Some("/abs"), false).unwrap_err();
        assert_eq!(refusal.code, "invalid_path");
    }

    #[test]
    fn a_directory_that_is_not_a_repository_is_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let refusal = list_changes_at(tmp.path(), None, true).unwrap_err();
        assert_eq!(refusal.code, "not_a_repository", "{refusal:?}");
    }

    /// Every file under `dir` (the `.git` directory too) by path and content.
    fn tree_hash(dir: &Path) -> String {
        fn walk(dir: &Path, hasher: &mut Sha256) {
            let mut entries: Vec<_> = std::fs::read_dir(dir)
                .unwrap()
                .map(|e| e.unwrap().path())
                .collect();
            entries.sort();
            for path in entries {
                hasher.update(path.to_string_lossy().as_bytes());
                let meta = std::fs::symlink_metadata(&path).unwrap();
                if meta.is_dir() {
                    walk(&path, hasher);
                } else if meta.is_file() {
                    hasher.update(std::fs::read(&path).unwrap());
                }
            }
        }
        let mut hasher = Sha256::new();
        walk(dir, &mut hasher);
        format!("{:x}", hasher.finalize())
    }

    #[test]
    fn reading_changes_leaves_the_tree_and_git_dir_byte_for_byte_unchanged() {
        let f = fixture();
        let before = (tree_hash(&f.wt), tree_hash(&f.root));
        let _ = list(&f.wt, false);
        for path in ["a.rs", "b.rs", "fresh.txt", "bin.dat", "gone.rs", "new.rs"] {
            let _ = file_diff_at(&f.wt, false, path, None, false);
        }
        let _ = list(&f.root, true);
        assert_eq!(before, (tree_hash(&f.wt), tree_hash(&f.root)), "SC-005");
    }
}
