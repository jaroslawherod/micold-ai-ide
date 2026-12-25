//! Git I/O boundary (FR-001a, FR-006, FR-009, FR-018).
//!
//! Mirrors the [`crate::workspaces::fs_scan::FolderScanner`] pattern: a trait for all git side effects,
//! a thin production impl ([`GitCli`], shelling out to the user's `git` binary), and an
//! in-memory [`FakeGit`] so the pure create/rollback/discovery orchestration is unit-testable
//! without a real repository (Constitution Principle I). Research R7 explains why the CLI is
//! used rather than libgit2/gitoxide. Contract: `contracts/git-trait.md`.

use std::io;
use std::path::Path;
use std::process::{Command, Output};

use crate::platform::process::no_window;
use crate::platform::protocol::messages::BranchContainment;

/// All git side effects the feature needs. See `contracts/git-trait.md`.
pub trait Git {
    /// Whether `dir` is the ROOT of a git repository — the open-project gate (FR-001a).
    /// Stricter than a `.git` existence check: uses `git rev-parse --show-toplevel` and
    /// compares it to `dir`.
    fn is_repo_root(&self, dir: &Path) -> bool;

    /// Whether a local branch already exists (FR-009).
    fn branch_exists(&self, repo: &Path, branch: &str) -> io::Result<bool>;

    /// Raw `git worktree list --porcelain` output for the pure parser (FR-018).
    fn worktree_list_porcelain(&self, repo: &Path) -> io::Result<String>;

    /// Create `branch` at HEAD and add a worktree bound to it at `path`, in one step
    /// (`git worktree add -b <branch> <path> HEAD`) (FR-006).
    fn worktree_add_new_branch(&self, repo: &Path, branch: &str, path: &Path) -> io::Result<()>;

    /// Create `branch` at `start` and add a worktree bound to it at `path`, in one step
    /// (`git worktree add -b <branch> <path> <start>`) (feature 483: a run starts at its group's
    /// base branch, not at the repository's HEAD).
    fn worktree_add_new_branch_at(
        &self,
        repo: &Path,
        branch: &str,
        start: &str,
        path: &Path,
    ) -> io::Result<()>;

    /// Every local and remote-tracking branch ref, one full refname per line, for
    /// [`crate::workspaces::worktree::parse_branch_refs`] (feature 016, FR-011).
    ///
    /// Reads local ref storage only — this MUST NOT contact a remote (FR-020, Constitution
    /// Principle IV). Contract: `contracts/git-trait-branches.md`.
    fn list_branch_refs(&self, repo: &Path) -> io::Result<String>;

    /// Check an EXISTING local `branch` out into a new worktree at `path`
    /// (`git worktree add <path> <branch>`) (feature 016, FR-004).
    ///
    /// Must not create, move, reset, or delete the branch: its tip is identical before and
    /// after, on success and on failure alike.
    fn worktree_add_existing_branch(
        &self,
        repo: &Path,
        branch: &str,
        path: &Path,
    ) -> io::Result<()>;

    /// Create-or-reset `branch` to HEAD and check it out at `path`
    /// (`git worktree add -B <branch> <path> HEAD`) (feature 016, FR-006).
    ///
    /// **Destructive**: discards whatever `branch` pointed at. Only ever called after the
    /// explicit confirmation FR-005 requires.
    fn worktree_add_reset_branch(&self, repo: &Path, branch: &str, path: &Path) -> io::Result<()>;

    /// Create local `branch` at `<remote>/<branch>`, set it to track that ref, and check it out
    /// at `path` (`git worktree add --track -b <branch> <path> <remote>/<branch>`) (feature 016,
    /// FR-017).
    ///
    /// The remote is named explicitly — never inferred via git's DWIM/`--guess-remote` — so a
    /// name present on several remotes has no ambiguity to resolve (research R4). Reads the
    /// remote-tracking ref already on disk; does not contact the remote (FR-020).
    fn worktree_add_tracking_branch(
        &self,
        repo: &Path,
        branch: &str,
        remote: &str,
        path: &Path,
    ) -> io::Result<()>;

    /// Remove a worktree registration (and its working dir when `force`) (FR-006b).
    fn worktree_remove(&self, repo: &Path, path: &Path, force: bool) -> io::Result<()>;

    /// Prune stale worktree admin records (FR-006b).
    fn worktree_prune(&self, repo: &Path) -> io::Result<()>;

    /// Delete a local branch (FR-006b). Idempotent: absence is not an error.
    fn branch_delete(&self, repo: &Path, branch: &str) -> io::Result<()>;

    /// Whether the checked-out tree at `worktree_path` declares any submodules (a
    /// `.gitmodules` file is present at its root) — checked against the worktree's own
    /// checkout, not the source repo (feature 010, contracts/git-trait-submodules.md).
    fn has_submodules(&self, worktree_path: &Path) -> bool;

    /// Initialize, fetch, and check out every submodule declared under `worktree_path`,
    /// recursively (submodules of submodules included):
    /// `git -C <worktree_path> submodule update --init --recursive` (feature 010).
    ///
    /// `on_line` is called with each line of git's own stdout/stderr as it is produced, so a
    /// slow fetch is visible to the user in real time instead of appearing to hang (feature
    /// 010 follow-up).
    fn submodule_update_init_recursive(
        &self,
        worktree_path: &Path,
        on_line: &mut dyn FnMut(String),
    ) -> io::Result<()>;

    /// Raw `git config --local --get-regexp ^remote\..+\.url$` output: the repository's own
    /// remote URLs, un-rewritten, for [`parse_remote_list`] (feature 034, research R5).
    ///
    /// Local config only — this MUST NOT contact a remote (Principle IV) and MUST NOT read global
    /// config, so the answer is the same wherever the daemon runs (FR-026). No remotes is
    /// `Ok("")`, not an error. Contract: `specs/034-github-issue-worktree/contracts/remote-list-rpc.md`.
    fn remote_list(&self, repo: &Path) -> io::Result<String>;

    /// The value of `key` in `repo`'s own (`--local`) git config, `None` when it is not set (#1723).
    ///
    /// Local config only, like [`Git::remote_list`]: it MUST NOT contact a remote and MUST NOT read
    /// global config, so the answer is the same wherever the daemon runs. The value has no
    /// trailing newline.
    fn config_local_get(&self, repo: &Path, key: &str) -> io::Result<Option<String>>;

    /// The commit local branch `branch` points at
    /// (`git rev-parse --verify --quiet refs/heads/<branch>^{commit}`), or `None` when the
    /// repository has no such branch or git could not be asked (feature 040, FR-015).
    ///
    /// Read-only: local ref storage, no fetch, nothing written. `branch` is only ever looked up
    /// under `refs/heads/`, never passed to git as a free argument.
    fn branch_tip(&self, repo: &Path, branch: &str) -> Option<String>;

    /// Whether commit `tip` is `head` or an ancestor of it
    /// (`git merge-base --is-ancestor <tip> <head>`): `Some(true)` on exit 0, `Some(false)` on
    /// exit 1, and `None` on anything else — a commit the repository does not hold, or git could
    /// not be asked (feature 040, FR-015, FR-017).
    ///
    /// Read-only: the local object store, no fetch, nothing written. Both arguments must be
    /// commit ids; the caller checks the one that arrives from outside.
    fn is_ancestor(&self, repo: &Path, tip: &str, head: &str) -> Option<bool>;

    /// `git merge-tree --write-tree -z --name-only <base_tip> <run_tip>` (feature 483, I2): the
    /// merged tree, or the conflicted paths. Writes only unreachable objects. An `Err` carries
    /// git's stderr (`runs::integrate::classify_stderr` reads it).
    fn merge_tree_write_tree(
        &self,
        repo: &Path,
        base_tip: &str,
        run_tip: &str,
    ) -> io::Result<MergeTree>;

    /// `git commit-tree <tree> -p <base_tip> -p <run_tip> -m <message>` (I4): the merge commit's
    /// id. No ref moves.
    fn commit_tree_merge(
        &self,
        repo: &Path,
        tree: &str,
        base_tip: &str,
        run_tip: &str,
        message: &str,
    ) -> io::Result<String>;

    /// `git update-ref refs/heads/<branch> <new> <old>` (I5): moves the branch only while it still
    /// points at `old`, so `Err` means it moved and nothing changed.
    fn update_ref_cas(&self, repo: &Path, branch: &str, new: &str, old: &str) -> io::Result<()>;

    /// `git -C <checkout> merge --no-edit --no-stat <branch>` (I5), where `<branch>` is a run's
    /// branch. git refuses, changing nothing, when local changes are in the way; `Err` carries its
    /// message.
    fn merge_in_checkout(&self, checkout: &Path, branch: &str) -> io::Result<()>;

    /// `git -C <checkout> merge --abort` when a merge is left in progress (`MERGE_HEAD` present);
    /// nothing otherwise (I5). `merge_in_checkout` already undoes its own failed merge and refuses
    /// one the user left in progress, so a caller has no need of this after it.
    fn merge_abort(&self, checkout: &Path) -> io::Result<()>;

    /// The review base of the worktree at `dir`: the merge-base of `HEAD` and the default branch,
    /// or why there is none (feature 482, research R7). Read-only.
    fn review_base(&self, dir: &Path) -> crate::review::base::Base;

    /// The merge-base of `HEAD` and local branch `branch` in the worktree at `dir`, or why there
    /// is none (feature 483, research R7): what Compare counts a run against when its group's
    /// base branch is not the default branch. Read-only.
    fn review_base_against(&self, dir: &Path, branch: &str) -> crate::review::base::Base;

    /// The entry's whole working-tree change in `dir`, whatever the toggles, with each file's
    /// change id (feature 1271, research R2, contracts/marks-wire.md § G2). Read-only.
    fn whole_change(
        &self,
        dir: &Path,
        scope: &crate::review::base::ReviewScope,
    ) -> io::Result<crate::review::marks::WholeChange>;

    /// The files changed in `dir` under `scope` and `toggles`, one row per path (feature 482,
    /// research R1, FR-002, FR-004, FR-005). Read-only.
    fn change_list(
        &self,
        dir: &Path,
        scope: crate::review::base::ReviewScope,
        toggles: crate::review::base::Toggles,
    ) -> io::Result<crate::review::changes::ChangeList>;

    /// [`Git::change_list`] limited to `paths`: exactly the full list's rows for them (feature
    /// 1275, research R5). A rename is found only when both its paths are given. Read-only.
    fn change_list_of(
        &self,
        dir: &Path,
        scope: crate::review::base::ReviewScope,
        toggles: crate::review::base::Toggles,
        paths: &[crate::review::RelPath],
    ) -> io::Result<crate::review::changes::ChangeList> {
        let mut list = self.change_list(dir, scope, toggles)?;
        list.files.retain(|row| paths.contains(&row.path));
        Ok(list)
    }

    /// The diff of `path` in `dir` under `scope` and `toggles`, with both versions' lines (feature
    /// 482, research R1, R8). `from` is a renamed file's old path. Over the R8 limits it answers
    /// `FileDiff::TooLarge` unless `force_large`. Read-only.
    fn file_diff(
        &self,
        dir: &Path,
        scope: &crate::review::base::ReviewScope,
        toggles: crate::review::base::Toggles,
        path: &crate::review::RelPath,
        from: Option<&crate::review::RelPath>,
        force_large: bool,
    ) -> io::Result<crate::review::diff::LoadedDiff>;

    /// Which of `paths` (files of the worktree at `dir`) git ignores (feature 482, research R9).
    /// A tracked file is never ignored. Read-only.
    fn ignored(
        &self,
        dir: &Path,
        paths: &[PathBuf],
    ) -> io::Result<std::collections::BTreeSet<PathBuf>>;

    /// The git metadata directories of the worktree at `dir`, absolute: its own git dir and the
    /// common dir (feature 482, research R9). Read-only.
    fn git_dirs(&self, dir: &Path) -> io::Result<Vec<PathBuf>>;

    /// The reflog entries of `refs` (`HEAD`, `refs/heads/<name>`) in the worktree at `dir`, as
    /// `git log -g --ignore-missing --date=unix --format=%gD%x09%H%x09%gs <refs> --` prints them
    /// (feature 1003, research R1). A ref without a reflog is skipped. Read-only.
    fn reflogs(&self, dir: &Path, refs: &[String]) -> io::Result<String>;

    /// The subject of the latest commit on the branch checked out in the worktree at `dir` that
    /// is not on the default branch and not a merge (feature 1504, FR-001 item 6, L7): `None` on
    /// a detached `HEAD`, without a review base, with no commit of its own, on error or timeout.
    /// Read-only.
    fn own_commit_subject(&self, dir: &Path) -> Option<String>;

    /// What deleting the worktree at `dir` would lose (#1602, FR-006): its changed and untracked
    /// files, and its commits not on the branch's upstream, else on no remote-tracking branch.
    /// Two local git calls, no remote. An error means git could not be read.
    fn worktree_loss(
        &self,
        dir: &Path,
    ) -> io::Result<crate::workspaces::worktree::loss::WorktreeLoss>;
}

/// One remote of a repository, as its own config names it (feature 034, research R5).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct GitRemote {
    /// `origin`, `upstream`, … — may contain dots.
    pub name: String,
    /// `remote.<name>.url` as written in the repository's config, not rewritten by `insteadOf`.
    pub url: String,
}

/// Parse [`Git::remote_list`] output into remotes, in config order, first URL per remote.
///
/// Each line is `remote.<name>.url <url>`: the name is everything between `remote.` and the last
/// `.url` (remote names may contain dots), the URL the rest of the line after the first space.
pub fn parse_remote_list(raw: &str) -> Vec<GitRemote> {
    let mut remotes: Vec<GitRemote> = Vec::new();
    for line in raw.lines() {
        let Some((key, url)) = line.split_once(' ') else {
            continue;
        };
        let Some(name) = key
            .strip_prefix("remote.")
            .and_then(|rest| rest.strip_suffix(".url"))
        else {
            continue;
        };
        if name.is_empty() || remotes.iter().any(|r| r.name == name) {
            continue;
        }
        remotes.push(GitRemote {
            name: name.to_string(),
            url: url.trim_end().to_string(),
        });
    }
    remotes
}

/// Whether a branch holds commits beyond its merged pull request (feature 040, data-model §6).
///
/// `tip` is the branch's commit as the repository holds it now, `head` the pull request's last
/// commit, and `ancestor` git's answer to "is `tip` an ancestor of `head`" (`None` when git could
/// not say). Pure, so the rule is tested without a repository.
pub fn containment(tip: Option<&str>, head: &str, ancestor: Option<bool>) -> BranchContainment {
    let Some(tip) = tip else {
        return BranchContainment::Unknown;
    };
    match ancestor {
        _ if tip == head => BranchContainment::Contained,
        Some(true) => BranchContainment::Contained,
        Some(false) => BranchContainment::Beyond,
        None => BranchContainment::Unknown,
    }
}

/// Production [`Git`] backed by the user's `git` binary (research R7). Cross-platform via the
/// git CLI (Constitution Principle VI); each method is a thin `std::process::Command`.
#[derive(Debug, Clone, Default)]
pub struct GitCli {
    /// Extra `-c key=value` pairs for the commands that reach a remote: a worktree add and the
    /// submodule fetch (#2126 M5b). Passed per command, never written to a git config file.
    config: Vec<String>,
    /// Extra environment for those commands. Core does not know what they carry: the caller says
    /// (a task's credential helper), and core stays token-agnostic.
    env: Vec<(String, String)>,
}

impl GitCli {
    /// A git boundary whose worktree-add and submodule commands run with `config` as leading
    /// `-c key=value` pairs and `env` added to their environment (#2126 M5b, FR-011). A child
    /// git of `submodule update` inherits both, so a private submodule is fetched the same way.
    #[must_use]
    pub fn with_extras(config: Vec<String>, env: Vec<(String, String)>) -> Self {
        Self { config, env }
    }

    /// `git [-c extra...] -C <repo> <args...>` with the extra environment, stdout on success.
    fn run_extra(&self, repo: &Path, args: &[&str]) -> io::Result<String> {
        let mut command = self.extra_command(repo, args);
        command
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());
        let output = crate::access::socket_peers::spawn(&mut command)?.wait_with_output()?;
        if output.status.success() {
            Ok(String::from_utf8_lossy(&output.stdout).into_owned())
        } else {
            Err(git_failed(args, &output.stderr))
        }
    }

    /// The command of [`Self::run_extra`], not yet run.
    fn extra_command(&self, repo: &Path, args: &[&str]) -> Command {
        let mut command = Command::new("git");
        no_window(&mut command);
        for pair in &self.config {
            command.arg("-c").arg(pair);
        }
        command.arg("-C").arg(repo).args(args);
        command.envs(self.env.iter().map(|(k, v)| (k, v)));
        command
    }

    /// Whether `checkout` has a merge left in progress (`MERGE_HEAD` present).
    fn merge_in_progress(&self, checkout: &Path) -> io::Result<bool> {
        Ok(local_only(no_window(&mut Command::new("git")))
            .arg("-C")
            .arg(checkout)
            .args(["rev-parse", "-q", "--verify", "MERGE_HEAD"])
            .output()?
            .status
            .success())
    }

    /// Create a git-CLI boundary.
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether git accepts `branch` as a branch name (`git check-ref-format --branch`); the error
    /// carries git's own message (feature 034, EC-3). git expands a shorthand such as `@{-1}` to
    /// the branch it stands for and accepts it, so a name that comes back changed is refused too.
    pub fn check_branch_name(&self, repo: &Path, branch: &str) -> io::Result<()> {
        let normal = run_git(repo, &["check-ref-format", "--branch", branch])?;
        if normal.trim_end_matches(['\r', '\n']) != branch {
            return Err(io::Error::other(format!(
                "'{branch}' is not a valid branch name: git reads it as a shorthand for '{}'",
                normal.trim()
            )));
        }
        Ok(())
    }
}

/// What `git merge-tree --write-tree` found (feature 483, I2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MergeTree {
    /// The merge is clean; its tree.
    Clean {
        /// The merged tree's id.
        tree: String,
    },
    /// The merge conflicts in these files; nothing was written to the repository's refs or files.
    Conflicts {
        /// The conflicted files.
        files: Vec<crate::review::RelPath>,
    },
}

/// Keep a read-only question to local objects (040 FR-016): in a partial clone git 2.44 and later
/// would otherwise fetch a missing object from the promisor remote, and no credential prompt may
/// hold the call. Older git ignores `GIT_NO_LAZY_FETCH`.
pub(crate) fn local_only(command: &mut Command) -> &mut Command {
    command
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_TERMINAL_PROMPT", "0")
}

/// Run `git -C <repo> <args...>`, returning stdout on success or an `io::Error` carrying
/// stderr on a non-zero exit.
pub(crate) fn run_git(repo: &Path, args: &[&str]) -> io::Result<String> {
    let output = git_output(repo, args)?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        Err(git_failed(args, &output.stderr))
    }
}

/// Run `git -C <repo> <args...>` and answer its raw output whatever its exit status.
pub(crate) fn git_output(repo: &Path, args: &[&str]) -> io::Result<Output> {
    no_window(&mut Command::new("git"))
        .arg("-C")
        .arg(repo)
        .args(args)
        .output()
}

/// The error of a git run that did not succeed, carrying what it said on `stderr`.
pub(crate) fn git_failed(args: &[&str], stderr: &[u8]) -> io::Error {
    io::Error::other(format!(
        "git {} failed: {}",
        args.join(" "),
        String::from_utf8_lossy(stderr).trim()
    ))
}

/// Whether two paths name the same location, resolving symlinks when both sides exist.
///
/// `git worktree list --porcelain` reports the fully resolved real path, while the app builds
/// its paths from the project root as the user opened it. When that root traverses a symlink
/// (a symlinked checkout, a symlinked home, `/tmp` on macOS) a raw `==` never matches. Falls
/// back to a literal comparison when either side cannot be canonicalized — the "already gone"
/// case, where the path no longer exists on disk. Mirrors [`GitCli::is_repo_root`].
///
/// The daemon matches a worktree named by a client against git's records with it too (016 BUG-004).
pub fn same_path(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

impl Git for GitCli {
    fn is_repo_root(&self, dir: &Path) -> bool {
        let Ok(out) = run_git(dir, &["rev-parse", "--show-toplevel"]) else {
            return false;
        };
        let toplevel = out.trim();
        // Compare canonically so trailing slashes / symlinks don't cause false negatives.
        match (std::fs::canonicalize(toplevel), std::fs::canonicalize(dir)) {
            (Ok(a), Ok(b)) => a == b,
            _ => Path::new(toplevel) == dir,
        }
    }

    fn branch_exists(&self, repo: &Path, branch: &str) -> io::Result<bool> {
        let refname = format!("refs/heads/{branch}");
        let output = git_output(repo, &["show-ref", "--verify", "--quiet", &refname])?;
        Ok(output.status.success())
    }

    fn worktree_list_porcelain(&self, repo: &Path) -> io::Result<String> {
        run_git(repo, &["worktree", "list", "--porcelain"])
    }

    fn worktree_add_new_branch(&self, repo: &Path, branch: &str, path: &Path) -> io::Result<()> {
        let path = path.to_string_lossy();
        self.run_extra(repo, &["worktree", "add", "-b", branch, &path, "HEAD"])
            .map(|_| ())
    }

    fn worktree_add_new_branch_at(
        &self,
        repo: &Path,
        branch: &str,
        start: &str,
        path: &Path,
    ) -> io::Result<()> {
        let path = path.to_string_lossy();
        self.run_extra(repo, &["worktree", "add", "-b", branch, &path, start])
            .map(|_| ())
    }

    fn list_branch_refs(&self, repo: &Path) -> io::Result<String> {
        // `for-each-ref` rather than `branch -a`: stable machine-readable output, no `*` marker
        // and no `HEAD ->` decoration to strip (research R6). Local ref storage only — no
        // network (FR-020).
        run_git(
            repo,
            &[
                "for-each-ref",
                "--format=%(refname)",
                "refs/heads",
                "refs/remotes",
            ],
        )
    }

    fn worktree_add_existing_branch(
        &self,
        repo: &Path,
        branch: &str,
        path: &Path,
    ) -> io::Result<()> {
        let path = path.to_string_lossy();
        // Positional branch, no `-b`: git checks the existing branch out and refuses if it is
        // already checked out elsewhere — the backstop behind pre-flight (research R2).
        self.run_extra(repo, &["worktree", "add", &path, branch])
            .map(|_| ())
    }

    fn worktree_add_reset_branch(&self, repo: &Path, branch: &str, path: &Path) -> io::Result<()> {
        let path = path.to_string_lossy();
        // `-B` = create-or-reset then check out, in one command, so there is never a window in
        // which the old branch is gone and no worktree exists yet (research R3).
        self.run_extra(repo, &["worktree", "add", "-B", branch, &path, "HEAD"])
            .map(|_| ())
    }

    fn worktree_add_tracking_branch(
        &self,
        repo: &Path,
        branch: &str,
        remote: &str,
        path: &Path,
    ) -> io::Result<()> {
        let path = path.to_string_lossy();
        let start_point = format!("{remote}/{branch}");
        self.run_extra(
            repo,
            &[
                "worktree",
                "add",
                "--track",
                "-b",
                branch,
                &path,
                &start_point,
            ],
        )
        .map(|_| ())
    }

    fn worktree_remove(&self, repo: &Path, path: &Path, force: bool) -> io::Result<()> {
        let path_arg = path.to_string_lossy();
        let mut args = vec!["worktree", "remove"];
        if force {
            args.push("--force");
        }
        args.push(&path_arg);
        let Err(err) = run_git(repo, &args) else {
            return Ok(());
        };
        // Idempotent, but not silent (feature 008, FR-023b). This previously discarded every
        // result with `let _ = ...` so that rollback and the missing-worktree edge case stayed
        // quiet — which also swallowed real failures like a locked worktree, reporting success
        // while the worktree survived on disk (BUG-001).
        //
        // Distinguish the two by outcome rather than by parsing git's message: prune the stale
        // registrations git itself would drop, then ask whether this path is still registered.
        // Gone => the caller got what it asked for. Still there => a genuine refusal.
        //
        // The prune is only a diagnostic step, so its own failure must not replace the reason
        // the removal failed — fall through to reporting `err`.
        let still_registered = self
            .worktree_prune(repo)
            .and_then(|()| self.worktree_list_porcelain(repo))
            .map(|list| {
                crate::workspaces::worktree::parse_worktrees(&list)
                    .iter()
                    .any(|r| same_path(&r.path, path))
            })
            // Can't tell (not a repo, git missing) — surface the original failure rather than
            // inventing a success.
            .unwrap_or(true);
        if still_registered {
            Err(err)
        } else {
            Ok(())
        }
    }

    fn worktree_prune(&self, repo: &Path) -> io::Result<()> {
        run_git(repo, &["worktree", "prune"]).map(|_| ())
    }

    fn branch_delete(&self, repo: &Path, branch: &str) -> io::Result<()> {
        // Outcome-based, like `worktree_remove` above (BUG-001): don't trust/parse git's own
        // exit status or message, ask git directly whether the branch is actually gone
        // afterward. Idempotent ("branch not found" is fine during rollback), but a branch that
        // demonstrably still exists (e.g. checked out elsewhere) is a genuine, reportable
        // refusal (feature 013, FR-015) — not silently swallowed.
        let attempt = run_git(repo, &["branch", "-D", branch]);
        match self.branch_exists(repo, branch) {
            Ok(false) => Ok(()),
            Ok(true) => Err(attempt.err().unwrap_or_else(|| {
                io::Error::other(format!("branch '{branch}' could not be deleted"))
            })),
            // Can't tell — surface rather than assume success.
            Err(e) => Err(e),
        }
    }

    fn has_submodules(&self, worktree_path: &Path) -> bool {
        worktree_path.join(".gitmodules").is_file()
    }

    fn remote_list(&self, repo: &Path) -> io::Result<String> {
        let args = ["config", "--local", "--get-regexp", r"^remote\..+\.url$"];
        let output = git_output(repo, &args)?;
        match output.status.code() {
            Some(0) => Ok(String::from_utf8_lossy(&output.stdout).into_owned()),
            // `--get-regexp` exits 1 when nothing matches: a repository without remotes.
            Some(1) => Ok(String::new()),
            _ => Err(git_failed(&args, &output.stderr)),
        }
    }

    fn config_local_get(&self, repo: &Path, key: &str) -> io::Result<Option<String>> {
        let args = ["config", "--local", "--get", key];
        let output = git_output(repo, &args)?;
        match output.status.code() {
            Some(0) => Ok(Some(
                String::from_utf8_lossy(&output.stdout)
                    .trim_end_matches(['\r', '\n'])
                    .to_owned(),
            )),
            // `--get` exits 1 when the key is not set.
            Some(1) => Ok(None),
            _ => Err(git_failed(&args, &output.stderr)),
        }
    }

    fn branch_tip(&self, repo: &Path, branch: &str) -> Option<String> {
        // A name carrying revision syntax (`~`, `^`, `@{`, `:`) would make git resolve another
        // commit than the branch's tip: such a name has no tip here.
        if !crate::workspaces::naming::is_valid_branch(branch) {
            return None;
        }
        // `--verify --quiet` answers a missing ref with a bare non-zero exit; `^{commit}` makes
        // the answer a commit id whatever the ref points at.
        let rev = format!("refs/heads/{branch}^{{commit}}");
        let output = local_only(no_window(&mut Command::new("git")))
            .arg("-C")
            .arg(repo)
            .args(["rev-parse", "--verify", "--quiet", &rev])
            .output()
            .ok()?;
        let tip = String::from_utf8_lossy(&output.stdout);
        let tip = tip.trim();
        (output.status.success() && !tip.is_empty()).then(|| tip.to_string())
    }

    fn is_ancestor(&self, repo: &Path, tip: &str, head: &str) -> Option<bool> {
        let output = local_only(no_window(&mut Command::new("git")))
            .arg("-C")
            .arg(repo)
            .args(["merge-base", "--is-ancestor", tip, head])
            .output()
            .ok()?;
        match output.status.code() {
            Some(0) => Some(true),
            Some(1) => Some(false),
            // 128 for a commit the repository does not hold; anything else is as little an answer.
            _ => None,
        }
    }

    fn merge_tree_write_tree(
        &self,
        repo: &Path,
        base_tip: &str,
        run_tip: &str,
    ) -> io::Result<MergeTree> {
        let output = local_only(no_window(&mut Command::new("git")))
            .arg("-C")
            .arg(repo)
            .args(["merge-tree", "--write-tree", "-z", "--name-only"])
            .args([base_tip, run_tip])
            .output()?;
        let stdout = String::from_utf8_lossy(&output.stdout);
        match output.status.code() {
            Some(0) => Ok(MergeTree::Clean {
                tree: stdout.split('\0').next().unwrap_or_default().to_owned(),
            }),
            Some(1) => Ok(MergeTree::Conflicts {
                files: crate::coordination::runs::integrate::parse_merge_tree_conflicts(&stdout),
            }),
            _ => Err(io::Error::other(
                String::from_utf8_lossy(&output.stderr).into_owned(),
            )),
        }
    }

    fn commit_tree_merge(
        &self,
        repo: &Path,
        tree: &str,
        base_tip: &str,
        run_tip: &str,
        message: &str,
    ) -> io::Result<String> {
        let out = run_git(
            repo,
            &[
                "commit-tree",
                tree,
                "-p",
                base_tip,
                "-p",
                run_tip,
                "-m",
                message,
            ],
        )?;
        Ok(out.trim().to_owned())
    }

    fn update_ref_cas(&self, repo: &Path, branch: &str, new: &str, old: &str) -> io::Result<()> {
        if !crate::workspaces::naming::is_valid_branch(branch) {
            return Err(io::Error::other(format!("{branch} is not a branch name")));
        }
        run_git(
            repo,
            &["update-ref", &format!("refs/heads/{branch}"), new, old],
        )
        .map(drop)
    }

    fn merge_in_checkout(&self, checkout: &Path, branch: &str) -> io::Result<()> {
        if !crate::workspaces::naming::is_valid_branch(branch) {
            return Err(io::Error::other(format!("{branch} is not a branch name")));
        }
        // A merge the user left in progress is theirs: refuse it by name and leave it alone, so
        // the abort below only ever undoes the merge this call started.
        if self.merge_in_progress(checkout)? {
            return Err(io::Error::other(
                "a merge is already in progress in the checkout; finish or abort it first",
            ));
        }
        // `refs/heads/` makes a same-named tag or a path unable to stand in for the branch.
        let output = local_only(no_window(&mut Command::new("git")))
            .arg("-C")
            .arg(checkout)
            .args(["merge", "--no-edit", "--no-stat"])
            .arg(format!("refs/heads/{branch}"))
            .output()?;
        if output.status.success() {
            return Ok(());
        }
        // git says why on stderr; on some refusals (a conflict) it uses stdout.
        let mut message = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        if message.is_empty() {
            message = String::from_utf8_lossy(&output.stdout).trim().to_owned();
        }
        // A conflict leaves this merge in progress; undo it so a refusal changes nothing.
        let _ = self.merge_abort(checkout);
        Err(io::Error::other(message))
    }

    fn merge_abort(&self, checkout: &Path) -> io::Result<()> {
        if self.merge_in_progress(checkout)? {
            run_git(checkout, &["merge", "--abort"]).map(drop)
        } else {
            Ok(())
        }
    }

    fn submodule_update_init_recursive(
        &self,
        worktree_path: &Path,
        on_line: &mut dyn FnMut(String),
    ) -> io::Result<()> {
        use std::io::{BufRead, BufReader};
        use std::process::Stdio;
        use std::sync::mpsc;

        let mut command = self.extra_command(
            worktree_path,
            &["submodule", "update", "--init", "--recursive"],
        );
        command.stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = crate::access::socket_peers::spawn(&mut command)?;

        // git interleaves progress/status lines across stdout and stderr; stream both live
        // (rather than buffering with `Command::output()` until the whole fetch finishes) so
        // a slow clone is visible line-by-line as it happens.
        let stdout = child
            .stdout
            .take()
            .expect("child spawned with piped stdout");
        let stderr = child
            .stderr
            .take()
            .expect("child spawned with piped stderr");
        let (tx, rx) = mpsc::channel::<String>();

        let tx_stdout = tx.clone();
        let stdout_handle = std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if tx_stdout.send(line).is_err() {
                    break;
                }
            }
        });
        let stderr_handle = std::thread::spawn(move || {
            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                if tx.send(line).is_err() {
                    break;
                }
            }
        });

        // Both senders above were moved into the reader threads, so this loop ends once both
        // threads finish (all output drained) and their senders drop.
        //
        // The lines are *also* retained here, not merely forwarded (FR-006/SC-003, found by
        // `010-submodule-worktree-support` T023's manual validation). Streaming them to `on_line`
        // makes them visible *while* the fetch runs; on failure they are the only place that says
        // which submodule failed and why — `git submodule update` reports both on its own output
        // and communicates nothing through its exit status but "something went wrong". Without
        // this, every failure reached the user as one fixed sentence: the progress had scrolled
        // past, and the error carried no words of git's own.
        let mut retained: Vec<String> = Vec::new();
        for line in rx {
            if retained.len() < FAILURE_CONTEXT_LINES {
                retained.push(line.clone());
            }
            on_line(line);
        }
        let _ = stdout_handle.join();
        let _ = stderr_handle.join();

        let status = child.wait()?;
        if status.success() {
            Ok(())
        } else {
            Err(io::Error::other(failure_message(&retained)))
        }
    }

    fn review_base(&self, dir: &Path) -> crate::review::base::Base {
        GitCli::review_base(self, dir)
    }

    fn review_base_against(&self, dir: &Path, branch: &str) -> crate::review::base::Base {
        GitCli::review_base_against(self, dir, branch)
    }

    fn whole_change(
        &self,
        dir: &Path,
        scope: &crate::review::base::ReviewScope,
    ) -> io::Result<crate::review::marks::WholeChange> {
        GitCli::whole_change(self, dir, scope)
    }

    fn change_list(
        &self,
        dir: &Path,
        scope: crate::review::base::ReviewScope,
        toggles: crate::review::base::Toggles,
    ) -> io::Result<crate::review::changes::ChangeList> {
        GitCli::change_list(self, dir, scope, toggles)
    }

    fn change_list_of(
        &self,
        dir: &Path,
        scope: crate::review::base::ReviewScope,
        toggles: crate::review::base::Toggles,
        paths: &[crate::review::RelPath],
    ) -> io::Result<crate::review::changes::ChangeList> {
        GitCli::change_list_of(self, dir, scope, toggles, paths)
    }

    fn file_diff(
        &self,
        dir: &Path,
        scope: &crate::review::base::ReviewScope,
        toggles: crate::review::base::Toggles,
        path: &crate::review::RelPath,
        from: Option<&crate::review::RelPath>,
        force_large: bool,
    ) -> io::Result<crate::review::diff::LoadedDiff> {
        GitCli::file_diff(self, dir, scope, toggles, path, from, force_large)
    }

    fn ignored(
        &self,
        dir: &Path,
        paths: &[PathBuf],
    ) -> io::Result<std::collections::BTreeSet<PathBuf>> {
        GitCli::ignored(self, dir, paths)
    }

    fn git_dirs(&self, dir: &Path) -> io::Result<Vec<PathBuf>> {
        GitCli::git_dirs(self, dir)
    }

    fn reflogs(&self, dir: &Path, refs: &[String]) -> io::Result<String> {
        GitCli::reflogs(self, dir, refs)
    }

    fn own_commit_subject(&self, dir: &Path) -> Option<String> {
        GitCli::own_commit_subject(self, dir)
    }

    fn worktree_loss(
        &self,
        dir: &Path,
    ) -> io::Result<crate::workspaces::worktree::loss::WorktreeLoss> {
        use crate::workspaces::worktree::loss::{parse_log, parse_status_z};
        let status = run_git(
            dir,
            &[
                "--no-optional-locks",
                "status",
                "--porcelain=v1",
                "-z",
                "--untracked-files=all",
            ],
        )?;
        // On no remote-tracking branch, whatever the branch's upstream is: a branch cut from
        // origin/main tracks it, and its pushed commits are not lost.
        let commits = run_git(
            dir,
            &["log", "--format=%h%x00%s", "HEAD", "--not", "--remotes"],
        )?;
        Ok(crate::workspaces::worktree::loss::WorktreeLoss {
            files: parse_status_z(&status),
            commits: parse_log(&commits),
        })
    }
}

/// How many of a failed fetch's output lines are retained for its error message. Generous, because
/// [`failure_message`] discards most of them again — this only has to be wide enough to still hold
/// the interesting ones after git's own repetition.
const FAILURE_CONTEXT_LINES: usize = 12;

/// How many *distinct* lines survive into the message. `git submodule update` retries a failed
/// clone once, so the same two `fatal:` lines arrive twice; after deduplication three or four lines
/// carry everything the user needs — the submodule path and the reason — and this is a message
/// rendered in a dialog, not a log.
const FAILURE_MESSAGE_LINES: usize = 4;

/// Build the failure message for a `git submodule update` that exited non-zero, from the output it
/// produced. Falls back to the bare summary when git said nothing at all — a message with a dangling
/// colon and no content would be worse than the summary alone.
fn failure_message(lines: &[String]) -> String {
    const SUMMARY: &str = "git submodule update --init --recursive failed";
    let mut context: Vec<&str> = Vec::new();
    for line in lines {
        let line = line.trim();
        // Deduplicated, not just capped: git's automatic retry repeats each `fatal:` verbatim, and a
        // message that says the same thing twice reads as noise rather than as detail.
        if line.is_empty() || context.contains(&line) {
            continue;
        }
        context.push(line);
        if context.len() == FAILURE_MESSAGE_LINES {
            break;
        }
    }
    if context.is_empty() {
        return SUMMARY.to_string();
    }
    format!("{SUMMARY}: {}", context.join("; "))
}

#[cfg(test)]
mod failure_message_tests {
    use super::*;

    #[test]
    fn git_s_own_words_are_carried_into_the_message() {
        let msg = failure_message(&[
            "Cloning into '/w/vendor/broken'...".into(),
            "fatal: repository '/nope' does not exist".into(),
            "fatal: clone of '/nope' into submodule path '/w/vendor/broken' failed".into(),
        ]);
        assert!(msg.contains("vendor/broken"), "{msg}");
        assert!(msg.contains("does not exist"), "{msg}");
    }

    #[test]
    fn git_s_retry_does_not_double_the_message() {
        // `submodule update` retries a failed clone once and repeats both `fatal:` lines verbatim.
        let fatal = "fatal: repository '/nope' does not exist";
        let clone = "fatal: clone of '/nope' into submodule path '/w/vendor/broken' failed";
        let msg = failure_message(&[
            fatal.into(),
            clone.into(),
            "Failed to clone 'vendor/broken'. Retry scheduled".into(),
            fatal.into(),
            clone.into(),
            "Failed to clone 'vendor/broken' a second time, aborting".into(),
        ]);
        assert_eq!(msg.matches("does not exist").count(), 1, "{msg}");
        assert!(msg.contains("vendor/broken"), "{msg}");
    }

    #[test]
    fn a_silent_failure_falls_back_to_the_summary_alone() {
        // No dangling colon, no empty tail — the summary has to stand on its own.
        assert_eq!(
            failure_message(&[]),
            "git submodule update --init --recursive failed"
        );
        assert_eq!(
            failure_message(&["   ".into(), "".into()]),
            "git submodule update --init --recursive failed"
        );
    }
}

// ---------------------------------------------------------------------------------------
// In-memory fake for unit tests. Public (not `#[cfg(test)]`) so integration tests in
// `tests/` can share it. Pure — no subprocess, deterministic.
// ---------------------------------------------------------------------------------------

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

/// An in-memory [`Git`] for tests: tracks repos, branches, and worktrees, and can be primed
/// to fail `worktree_add_new_branch` to exercise rollback (contract git-trait.md).
#[derive(Debug, Default)]
pub struct FakeGit {
    inner: RefCell<FakeState>,
}

#[derive(Debug, Default)]
struct FakeState {
    repos: BTreeSet<PathBuf>,
    branches: BTreeMap<PathBuf, BTreeSet<String>>,
    /// repo -> remote-tracking branches, stored as `<remote>/<branch>` (feature 016).
    remote_branches: BTreeMap<PathBuf, BTreeSet<String>>,
    /// repo -> local branch -> its upstream, as `<remote>/<branch>` (feature 016).
    upstreams: BTreeMap<PathBuf, BTreeMap<String, String>>,
    /// repo -> (remote name, URL), in the order added (feature 034).
    remotes: BTreeMap<PathBuf, Vec<(String, String)>>,
    /// repo -> (local config key, value), as scripted (#1723).
    local_config: BTreeMap<(PathBuf, String), String>,
    /// repo -> local branch -> the commit it points at, as scripted (feature 040).
    branch_tips: BTreeMap<PathBuf, BTreeMap<String, String>>,
    /// repo -> (tip, head) -> whether `tip` is an ancestor of `head`, as scripted (feature 040).
    ancestry: BTreeMap<PathBuf, BTreeMap<(String, String), bool>>,
    /// repo -> list of (worktree path, branch).
    worktrees: BTreeMap<PathBuf, Vec<(PathBuf, String)>>,
    /// Branches passed to `worktree_add_existing_branch`, in call order (feature 016 assertions).
    add_existing_calls: BTreeMap<PathBuf, Vec<String>>,
    /// Branches passed to `worktree_add_reset_branch`, in call order (feature 016 assertions).
    add_reset_calls: BTreeMap<PathBuf, Vec<String>>,
    /// When true, the next `worktree_add_new_branch` fails (after creating the branch, to
    /// mimic a checkout failure) so rollback ordering can be asserted.
    fail_next_add: bool,
    /// When true, the next `worktree_remove` fails, standing in for a locked worktree or a
    /// branch checked out elsewhere (feature 008, FR-023).
    fail_next_remove: bool,
    /// When true, the next `branch_delete` fails to actually remove the branch — a genuine
    /// refusal (feature 013, FR-015), as opposed to the ordinary idempotent "already absent"
    /// case.
    fail_next_branch_delete: bool,
    /// Worktree paths primed to report `has_submodules == true` (feature 010).
    submodules: BTreeSet<PathBuf>,
    /// When true, the next `submodule_update_init_recursive` call fails (feature 010).
    fail_next_submodule_update: bool,
    /// Log of paths passed to `submodule_update_init_recursive`, in call order (test
    /// assertions, feature 010).
    submodule_update_calls: Vec<PathBuf>,
    /// Canned lines fed to `on_line` on the next `submodule_update_init_recursive` call, to
    /// exercise the progress-streaming plumbing without a real subprocess (feature 010
    /// follow-up).
    submodule_progress_lines: Vec<String>,
    /// (worktree dir, refs) -> the reflog text `reflogs` answers, as scripted (feature 1003).
    reflogs: BTreeMap<(PathBuf, Vec<String>), String>,
    /// worktree dir -> the answer `whole_change` gives, as scripted (feature 1271); an unscripted
    /// dir has an empty whole change.
    whole_changes: BTreeMap<PathBuf, crate::review::marks::WholeChange>,
    /// worktree dir -> the subject `own_commit_subject` answers, as scripted (feature 1504); an
    /// unscripted dir has no commit of its own.
    own_commits: BTreeMap<PathBuf, String>,
    /// worktree dir -> the answer `worktree_loss` gives, as scripted (#1602); an unscripted dir
    /// fails, as a git that cannot read it.
    losses: BTreeMap<PathBuf, crate::workspaces::worktree::loss::WorktreeLoss>,
}

impl FakeGit {
    /// A fake with no repos.
    pub fn new() -> Self {
        Self::default()
    }

    /// Answer `reflogs(dir, refs)` with `text` (feature 1003); an unscripted call fails.
    pub fn with_reflog(self, dir: impl Into<PathBuf>, refs: &[&str], text: &str) -> Self {
        let refs = refs.iter().map(|r| r.to_string()).collect();
        self.inner
            .borrow_mut()
            .reflogs
            .insert((dir.into(), refs), text.to_string());
        self
    }

    /// Answer `whole_change(dir, _)` with `change` (feature 1271).
    pub fn with_whole_change(
        self,
        dir: impl Into<PathBuf>,
        change: crate::review::marks::WholeChange,
    ) -> Self {
        self.inner
            .borrow_mut()
            .whole_changes
            .insert(dir.into(), change);
        self
    }

    /// Script what [`Git::worktree_loss`] answers for `dir` (#1602).
    pub fn with_loss(
        self,
        dir: impl Into<PathBuf>,
        loss: crate::workspaces::worktree::loss::WorktreeLoss,
    ) -> Self {
        self.inner.borrow_mut().losses.insert(dir.into(), loss);
        self
    }

    /// Answer `own_commit_subject(dir)` with `subject` (feature 1504, L7).
    pub fn with_own_commit(self, dir: impl Into<PathBuf>, subject: &str) -> Self {
        self.inner
            .borrow_mut()
            .own_commits
            .insert(dir.into(), subject.to_string());
        self
    }

    /// Register `repo` as an existing git repository root.
    pub fn with_repo(self, repo: impl Into<PathBuf>) -> Self {
        self.inner.borrow_mut().repos.insert(repo.into());
        self
    }

    /// Pre-existing branch (for duplicate-detection tests).
    pub fn with_branch(self, repo: impl Into<PathBuf>, branch: &str) -> Self {
        self.inner
            .borrow_mut()
            .branches
            .entry(repo.into())
            .or_default()
            .insert(branch.to_string());
        self
    }

    /// Pre-existing remote-tracking branch, as if a previous `git fetch` had brought it down
    /// (feature 016). Stored as `refs/remotes/<remote>/<branch>`.
    pub fn with_remote_branch(self, repo: impl Into<PathBuf>, remote: &str, branch: &str) -> Self {
        self.inner
            .borrow_mut()
            .remote_branches
            .entry(repo.into())
            .or_default()
            .insert(format!("{remote}/{branch}"));
        self
    }

    /// Pre-register a worktree bound to `branch` at `path` without going through a create
    /// (feature 016). Needed to stage the "branch already checked out" cases — including the
    /// project's own checkout, registered by passing the repo root as `path`.
    pub fn with_worktree(
        self,
        repo: impl Into<PathBuf>,
        path: impl Into<PathBuf>,
        branch: &str,
    ) -> Self {
        self.inner
            .borrow_mut()
            .worktrees
            .entry(repo.into())
            .or_default()
            .push((path.into(), branch.to_string()));
        self
    }

    /// Snapshot the remote-tracking branches known for a repo, as `<remote>/<branch>` (test
    /// assertions, feature 016 — used to prove no code path ever writes a remote ref).
    pub fn remote_branches(&self, repo: &Path) -> Vec<String> {
        self.inner
            .borrow()
            .remote_branches
            .get(repo)
            .map(|s| s.iter().cloned().collect())
            .unwrap_or_default()
    }

    /// The upstream recorded for a local branch, as `<remote>/<branch>` (feature 016).
    pub fn upstream(&self, repo: &Path, branch: &str) -> Option<String> {
        self.inner
            .borrow()
            .upstreams
            .get(repo)
            .and_then(|m| m.get(branch))
            .cloned()
    }

    /// Branches passed to `worktree_add_existing_branch`, in call order (feature 016).
    pub fn add_existing_calls(&self, repo: &Path) -> Vec<String> {
        self.inner
            .borrow()
            .add_existing_calls
            .get(repo)
            .cloned()
            .unwrap_or_default()
    }

    /// Branches passed to `worktree_add_reset_branch`, in call order (feature 016).
    pub fn add_reset_calls(&self, repo: &Path) -> Vec<String> {
        self.inner
            .borrow()
            .add_reset_calls
            .get(repo)
            .cloned()
            .unwrap_or_default()
    }

    /// Prime the next `worktree_add_new_branch` to fail (rollback tests).
    pub fn failing_next_add(self) -> Self {
        self.inner.borrow_mut().fail_next_add = true;
        self
    }

    /// Prime the next `worktree_remove` to fail — a locked worktree, a branch checked out
    /// elsewhere, or a permission error (feature 008, FR-023 delete-failure reporting).
    pub fn failing_next_remove(self) -> Self {
        self.inner.borrow_mut().fail_next_remove = true;
        self
    }

    /// Prime the next `branch_delete` to genuinely fail — the branch is left registered rather
    /// than removed (feature 013, FR-015 delete-failure reporting).
    pub fn failing_next_branch_delete(self) -> Self {
        self.inner.borrow_mut().fail_next_branch_delete = true;
        self
    }

    /// Prime `worktree_path` to report `has_submodules == true` (feature 010).
    pub fn with_submodules(self, worktree_path: impl Into<PathBuf>) -> Self {
        self.inner
            .borrow_mut()
            .submodules
            .insert(worktree_path.into());
        self
    }

    /// Prime the next `submodule_update_init_recursive` call to fail (rollback tests,
    /// feature 010).
    pub fn failing_next_submodule_update(self) -> Self {
        self.inner.borrow_mut().fail_next_submodule_update = true;
        self
    }

    /// Prime the next `submodule_update_init_recursive` call to report `lines` via `on_line`,
    /// in order, before returning (feature 010 follow-up — exercises progress streaming).
    pub fn with_submodule_progress_lines(self, lines: Vec<String>) -> Self {
        self.inner.borrow_mut().submodule_progress_lines = lines;
        self
    }

    /// Snapshot of paths passed to `submodule_update_init_recursive`, in call order (test
    /// assertions, feature 010).
    pub fn submodule_update_calls(&self) -> Vec<PathBuf> {
        self.inner.borrow().submodule_update_calls.clone()
    }

    /// A remote of `repo`, listed by [`Git::remote_list`] in the order added (feature 034).
    pub fn with_remote(self, repo: impl Into<PathBuf>, name: &str, url: &str) -> Self {
        self.inner
            .borrow_mut()
            .remotes
            .entry(repo.into())
            .or_default()
            .push((name.to_string(), url.to_string()));
        self
    }

    /// Script [`Git::config_local_get`]: `key` is set to `value` in `repo`'s local config (#1723).
    pub fn with_local_config(self, repo: impl Into<PathBuf>, key: &str, value: &str) -> Self {
        self.inner
            .borrow_mut()
            .local_config
            .insert((repo.into(), key.to_string()), value.to_string());
        self
    }

    /// Script [`Git::branch_tip`]: `branch` of `repo` points at `commit` (feature 040). A branch
    /// not scripted has no tip.
    pub fn with_branch_tip(self, repo: impl Into<PathBuf>, branch: &str, commit: &str) -> Self {
        self.inner
            .borrow_mut()
            .branch_tips
            .entry(repo.into())
            .or_default()
            .insert(branch.to_string(), commit.to_string());
        self
    }

    /// Script [`Git::is_ancestor`] for one `(tip, head)` pair of `repo` (feature 040). A pair not
    /// scripted is unknown, as a commit the repository does not hold is.
    pub fn with_ancestry(
        self,
        repo: impl Into<PathBuf>,
        tip: &str,
        head: &str,
        is_ancestor: bool,
    ) -> Self {
        self.inner
            .borrow_mut()
            .ancestry
            .entry(repo.into())
            .or_default()
            .insert((tip.to_string(), head.to_string()), is_ancestor);
        self
    }

    /// Snapshot the branches known for a repo (test assertions).
    pub fn branches(&self, repo: &Path) -> Vec<String> {
        self.inner
            .borrow()
            .branches
            .get(repo)
            .map(|s| s.iter().cloned().collect())
            .unwrap_or_default()
    }

    /// Snapshot the worktree (path, branch) pairs for a repo (test assertions).
    pub fn worktrees(&self, repo: &Path) -> Vec<(PathBuf, String)> {
        self.inner
            .borrow()
            .worktrees
            .get(repo)
            .cloned()
            .unwrap_or_default()
    }
}

impl Git for FakeGit {
    fn is_repo_root(&self, dir: &Path) -> bool {
        self.inner.borrow().repos.contains(dir)
    }

    fn branch_exists(&self, repo: &Path, branch: &str) -> io::Result<bool> {
        Ok(self
            .inner
            .borrow()
            .branches
            .get(repo)
            .is_some_and(|b| b.contains(branch)))
    }

    fn worktree_list_porcelain(&self, repo: &Path) -> io::Result<String> {
        let state = self.inner.borrow();
        let mut out = String::new();
        if let Some(list) = state.worktrees.get(repo) {
            for (path, branch) in list {
                out.push_str(&format!("worktree {}\n", path.display()));
                out.push_str("HEAD 0000000000000000000000000000000000000000\n");
                out.push_str(&format!("branch refs/heads/{branch}\n\n"));
            }
        }
        Ok(out)
    }

    fn worktree_add_new_branch(&self, repo: &Path, branch: &str, path: &Path) -> io::Result<()> {
        let mut state = self.inner.borrow_mut();
        // Mimic git: the branch is created first.
        state
            .branches
            .entry(repo.to_path_buf())
            .or_default()
            .insert(branch.to_string());
        if state.fail_next_add {
            state.fail_next_add = false;
            // Branch created but worktree registration/checkout "failed" — leaves the branch
            // behind, which rollback must clean up.
            return Err(io::Error::other("simulated worktree add failure"));
        }
        state
            .worktrees
            .entry(repo.to_path_buf())
            .or_default()
            .push((path.to_path_buf(), branch.to_string()));
        Ok(())
    }

    fn worktree_add_new_branch_at(
        &self,
        repo: &Path,
        branch: &str,
        _start: &str,
        path: &Path,
    ) -> io::Result<()> {
        // The fake keeps no commits, so where the branch starts is not observable here.
        self.worktree_add_new_branch(repo, branch, path)
    }

    fn list_branch_refs(&self, repo: &Path) -> io::Result<String> {
        let state = self.inner.borrow();
        let mut out = String::new();
        if let Some(branches) = state.branches.get(repo) {
            for b in branches {
                out.push_str(&format!("refs/heads/{b}\n"));
            }
        }
        if let Some(remotes) = state.remote_branches.get(repo) {
            // Emit the symbolic alias real git emits, so the parser's filtering is exercised
            // rather than assumed.
            let names: BTreeSet<&str> =
                remotes.iter().filter_map(|r| r.split('/').next()).collect();
            for remote in names {
                out.push_str(&format!("refs/remotes/{remote}/HEAD\n"));
            }
            for r in remotes {
                out.push_str(&format!("refs/remotes/{r}\n"));
            }
        }
        Ok(out)
    }

    fn worktree_add_existing_branch(
        &self,
        repo: &Path,
        branch: &str,
        path: &Path,
    ) -> io::Result<()> {
        let mut state = self.inner.borrow_mut();
        state
            .add_existing_calls
            .entry(repo.to_path_buf())
            .or_default()
            .push(branch.to_string());
        // Mirror git's refusals: the branch must exist and must not be checked out elsewhere.
        if !state.branches.get(repo).is_some_and(|b| b.contains(branch)) {
            return Err(io::Error::other(format!("invalid reference: {branch}")));
        }
        if state
            .worktrees
            .get(repo)
            .is_some_and(|list| list.iter().any(|(_, b)| b == branch))
        {
            return Err(io::Error::other(format!(
                "'{branch}' is already checked out"
            )));
        }
        if state.fail_next_add {
            state.fail_next_add = false;
            // Deliberately leaves the branch untouched — reuse never creates it, so a failure
            // here has nothing of its own to clean up (FR-008).
            return Err(io::Error::other("simulated worktree add failure"));
        }
        state
            .worktrees
            .entry(repo.to_path_buf())
            .or_default()
            .push((path.to_path_buf(), branch.to_string()));
        Ok(())
    }

    fn worktree_add_reset_branch(&self, repo: &Path, branch: &str, path: &Path) -> io::Result<()> {
        let mut state = self.inner.borrow_mut();
        state
            .add_reset_calls
            .entry(repo.to_path_buf())
            .or_default()
            .push(branch.to_string());
        // Mimic `-B`: the branch is created/reset first, so a later checkout failure leaves it
        // in place — exactly what rollback must then clean up.
        state
            .branches
            .entry(repo.to_path_buf())
            .or_default()
            .insert(branch.to_string());
        if state.fail_next_add {
            state.fail_next_add = false;
            return Err(io::Error::other("simulated worktree add failure"));
        }
        state
            .worktrees
            .entry(repo.to_path_buf())
            .or_default()
            .push((path.to_path_buf(), branch.to_string()));
        Ok(())
    }

    fn worktree_add_tracking_branch(
        &self,
        repo: &Path,
        branch: &str,
        remote: &str,
        path: &Path,
    ) -> io::Result<()> {
        let mut state = self.inner.borrow_mut();
        let start_point = format!("{remote}/{branch}");
        if !state
            .remote_branches
            .get(repo)
            .is_some_and(|r| r.contains(&start_point))
        {
            return Err(io::Error::other(format!(
                "invalid reference: {start_point}"
            )));
        }
        state
            .branches
            .entry(repo.to_path_buf())
            .or_default()
            .insert(branch.to_string());
        state
            .upstreams
            .entry(repo.to_path_buf())
            .or_default()
            .insert(branch.to_string(), start_point);
        if state.fail_next_add {
            state.fail_next_add = false;
            // Local branch created, checkout failed — rollback deletes it (it is ours).
            return Err(io::Error::other("simulated worktree add failure"));
        }
        state
            .worktrees
            .entry(repo.to_path_buf())
            .or_default()
            .push((path.to_path_buf(), branch.to_string()));
        Ok(())
    }

    fn worktree_remove(&self, repo: &Path, path: &Path, _force: bool) -> io::Result<()> {
        {
            let mut state = self.inner.borrow_mut();
            if state.fail_next_remove {
                state.fail_next_remove = false;
                // Nothing is unregistered — the worktree survives, as it would on a real
                // locked-worktree failure.
                return Err(io::Error::other("simulated worktree remove failure"));
            }
        }
        if let Some(list) = self.inner.borrow_mut().worktrees.get_mut(repo) {
            list.retain(|(p, _)| p != path);
        }
        Ok(())
    }

    fn worktree_prune(&self, _repo: &Path) -> io::Result<()> {
        Ok(())
    }

    fn branch_delete(&self, repo: &Path, branch: &str) -> io::Result<()> {
        let mut state = self.inner.borrow_mut();
        if state.fail_next_branch_delete {
            state.fail_next_branch_delete = false;
            // Left registered — the branch really does survive, as it would on a genuine
            // real-git refusal.
            return Err(io::Error::other("simulated branch delete failure"));
        }
        if let Some(b) = state.branches.get_mut(repo) {
            b.remove(branch);
        }
        // A deleted branch takes its upstream config with it; the remote-tracking ref itself is
        // untouched (feature 016).
        if let Some(u) = state.upstreams.get_mut(repo) {
            u.remove(branch);
        }
        Ok(())
    }

    fn has_submodules(&self, worktree_path: &Path) -> bool {
        self.inner.borrow().submodules.contains(worktree_path)
    }

    fn remote_list(&self, repo: &Path) -> io::Result<String> {
        let state = self.inner.borrow();
        let mut out = String::new();
        for (name, url) in state.remotes.get(repo).into_iter().flatten() {
            out.push_str(&format!("remote.{name}.url {url}\n"));
        }
        Ok(out)
    }

    fn config_local_get(&self, repo: &Path, key: &str) -> io::Result<Option<String>> {
        let state = self.inner.borrow();
        Ok(state
            .local_config
            .get(&(repo.to_path_buf(), key.to_string()))
            .cloned())
    }

    fn branch_tip(&self, repo: &Path, branch: &str) -> Option<String> {
        self.inner
            .borrow()
            .branch_tips
            .get(repo)
            .and_then(|tips| tips.get(branch))
            .cloned()
    }

    fn is_ancestor(&self, repo: &Path, tip: &str, head: &str) -> Option<bool> {
        self.inner
            .borrow()
            .ancestry
            .get(repo)
            .and_then(|pairs| pairs.get(&(tip.to_string(), head.to_string())))
            .copied()
    }

    fn merge_tree_write_tree(
        &self,
        _repo: &Path,
        _base_tip: &str,
        _run_tip: &str,
    ) -> io::Result<MergeTree> {
        Ok(MergeTree::Clean {
            tree: "fake-tree".into(),
        })
    }

    fn commit_tree_merge(
        &self,
        _repo: &Path,
        _tree: &str,
        base_tip: &str,
        run_tip: &str,
        _message: &str,
    ) -> io::Result<String> {
        Ok(format!("merge-{base_tip}-{run_tip}"))
    }

    fn update_ref_cas(&self, repo: &Path, branch: &str, new: &str, old: &str) -> io::Result<()> {
        let mut inner = self.inner.borrow_mut();
        let tip = inner
            .branch_tips
            .get_mut(repo)
            .and_then(|tips| tips.get_mut(branch))
            .ok_or_else(|| io::Error::other(format!("no branch {branch}")))?;
        if tip != old {
            return Err(io::Error::other(format!("{branch} is not at {old}")));
        }
        *tip = new.to_owned();
        Ok(())
    }

    fn merge_in_checkout(&self, _checkout: &Path, _branch: &str) -> io::Result<()> {
        Ok(())
    }

    fn merge_abort(&self, _checkout: &Path) -> io::Result<()> {
        Ok(())
    }

    fn submodule_update_init_recursive(
        &self,
        worktree_path: &Path,
        on_line: &mut dyn FnMut(String),
    ) -> io::Result<()> {
        let mut state = self.inner.borrow_mut();
        state
            .submodule_update_calls
            .push(worktree_path.to_path_buf());
        let lines = std::mem::take(&mut state.submodule_progress_lines);
        let should_fail = state.fail_next_submodule_update;
        state.fail_next_submodule_update = false;
        drop(state);

        for line in lines {
            on_line(line);
        }
        if should_fail {
            Err(io::Error::other("simulated submodule update failure"))
        } else {
            Ok(())
        }
    }

    /// No default branch: a fake repository has no history to compare.
    fn review_base(&self, _dir: &Path) -> crate::review::base::Base {
        crate::review::base::Base::Unavailable(
            crate::review::base::BaseUnavailable::NoDefaultBranch,
        )
    }

    /// No such branch: a fake repository has no history to compare.
    fn review_base_against(&self, _dir: &Path, _branch: &str) -> crate::review::base::Base {
        crate::review::base::Base::Unavailable(
            crate::review::base::BaseUnavailable::NoDefaultBranch,
        )
    }

    /// The scripted whole change of `dir`, else none: a fake repository has no files.
    fn whole_change(
        &self,
        dir: &Path,
        _scope: &crate::review::base::ReviewScope,
    ) -> io::Result<crate::review::marks::WholeChange> {
        Ok(self
            .inner
            .borrow()
            .whole_changes
            .get(dir)
            .cloned()
            .unwrap_or_default())
    }

    /// Nothing changed: a fake repository has no files.
    fn change_list(
        &self,
        _dir: &Path,
        scope: crate::review::base::ReviewScope,
        _toggles: crate::review::base::Toggles,
    ) -> io::Result<crate::review::changes::ChangeList> {
        Ok(crate::review::changes::ChangeList {
            files: Vec::new(),
            scope,
        })
    }

    /// No diff: a fake repository has no files.
    fn file_diff(
        &self,
        _dir: &Path,
        _scope: &crate::review::base::ReviewScope,
        _toggles: crate::review::base::Toggles,
        _path: &crate::review::RelPath,
        _from: Option<&crate::review::RelPath>,
        _force_large: bool,
    ) -> io::Result<crate::review::diff::LoadedDiff> {
        Ok(crate::review::diff::LoadedDiff {
            diff: crate::review::diff::FileDiff::Text(Vec::new()),
            old: None,
            new: None,
            spans: crate::review::diff::Spans::default(),
        })
    }

    /// Nothing is ignored in the fake.
    fn ignored(
        &self,
        _dir: &Path,
        _paths: &[PathBuf],
    ) -> io::Result<std::collections::BTreeSet<PathBuf>> {
        Ok(std::collections::BTreeSet::new())
    }

    /// The fake has no git metadata on disk.
    fn git_dirs(&self, _dir: &Path) -> io::Result<Vec<PathBuf>> {
        Ok(Vec::new())
    }

    /// The text scripted by [`FakeGit::with_reflog`] for exactly `dir` and `refs`; anything else
    /// fails, as a git that cannot read the record.
    fn reflogs(&self, dir: &Path, refs: &[String]) -> io::Result<String> {
        self.inner
            .borrow()
            .reflogs
            .get(&(dir.to_path_buf(), refs.to_vec()))
            .cloned()
            .ok_or_else(|| io::Error::other("no reflog scripted"))
    }

    /// The subject scripted by [`FakeGit::with_own_commit`], else none.
    fn own_commit_subject(&self, dir: &Path) -> Option<String> {
        self.inner.borrow().own_commits.get(dir).cloned()
    }

    /// The loss scripted by [`FakeGit::with_loss`], else a failure.
    fn worktree_loss(
        &self,
        dir: &Path,
    ) -> io::Result<crate::workspaces::worktree::loss::WorktreeLoss> {
        self.inner
            .borrow()
            .losses
            .get(dir)
            .cloned()
            .ok_or_else(|| io::Error::other("no loss scripted"))
    }
}

#[cfg(test)]
mod config_local_get_tests {
    use super::*;

    fn run(dir: &Path, args: &[&str]) {
        let out = git_output(dir, args).expect("git runs");
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    #[test]
    fn git_cli_reads_a_set_key_and_reports_an_unset_one() {
        let dir = tempfile::tempdir().unwrap();
        run(dir.path(), &["init", "-q"]);
        let git = GitCli::new();
        assert_eq!(
            git.config_local_get(dir.path(), "micold.projectId")
                .unwrap(),
            None
        );
        run(
            dir.path(),
            &["config", "--local", "micold.projectId", "team-x"],
        );
        assert_eq!(
            git.config_local_get(dir.path(), "micold.projectId")
                .unwrap(),
            Some("team-x".to_owned())
        );
        run(
            dir.path(),
            &["config", "--local", "--unset", "micold.projectId"],
        );
        assert_eq!(
            git.config_local_get(dir.path(), "micold.projectId")
                .unwrap(),
            None
        );
    }

    #[test]
    fn fake_git_answers_only_the_scripted_key_of_the_scripted_repo() {
        let git = FakeGit::new().with_local_config("/r", "micold.projectId", "v");
        assert_eq!(
            git.config_local_get(Path::new("/r"), "micold.projectId")
                .unwrap(),
            Some("v".to_owned())
        );
        assert_eq!(
            git.config_local_get(Path::new("/r"), "other").unwrap(),
            None
        );
        assert_eq!(
            git.config_local_get(Path::new("/x"), "micold.projectId")
                .unwrap(),
            None
        );
    }
}

/// #2126 M5b T048f: the extra `-c` pairs and environment of a task's worktree create reach the
/// commands that fetch (the worktree add and the submodule update), and only those.
#[cfg(test)]
mod extras_tests {
    use super::*;

    fn extras() -> GitCli {
        GitCli::with_extras(
            vec!["micold.probe=from-config".into()],
            vec![("MICOLD_PROBE_ENV".into(), "from-env".into())],
        )
    }

    #[test]
    fn the_submodule_command_carries_the_extra_pairs_and_environment() {
        let command = extras().extra_command(Path::new("/w"), &["submodule", "update"]);
        let args: Vec<_> = command
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            args,
            [
                "-c",
                "micold.probe=from-config",
                "-C",
                "/w",
                "submodule",
                "update"
            ]
        );
        let env: Vec<_> = command
            .get_envs()
            .map(|(k, v)| {
                (
                    k.to_string_lossy().into_owned(),
                    v.map(|v| v.to_string_lossy().into_owned()),
                )
            })
            .collect();
        assert!(env.contains(&("MICOLD_PROBE_ENV".into(), Some("from-env".into()))));
    }

    #[test]
    fn git_sees_the_extra_pair_and_a_plain_boundary_adds_nothing() {
        let dir = tempfile::tempdir().unwrap();
        run_git(dir.path(), &["init", "-q"]).unwrap();
        let seen = extras()
            .run_extra(dir.path(), &["config", "--get", "micold.probe"])
            .unwrap();
        assert_eq!(seen.trim(), "from-config");
        let plain = GitCli::new().extra_command(dir.path(), &["status"]);
        assert_eq!(plain.get_args().count(), 3, "no -c pair");
        assert_eq!(plain.get_envs().count(), 0);
    }
}
