//! What of a worker's work is saved nowhere but on this daemon (#2915 FR-018, research R9), read
//! with git only, and the keeper that remembers what was pushed.
//!
//! A commit is saved when a remote-tracking ref had it, now or at any earlier look: the keeper
//! copies the tips of `refs/remotes/*` to `refs/micold/saved/*`, so that a branch that was merged,
//! deleted on the remote and pruned still counts as pushed. Whatever cannot be read is *unknown*,
//! never *nothing unsaved*.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;

use futures_util::future::try_join_all;
use micold_core::workspaces::unsaved::{
    FileState, RepositoryUnsaved, UnsavedFile, UnsavedWork, Why, COMMITS, SAVED_IDS,
};
use micold_core::workspaces::worktree::loss::parse_log;
use tokio::io::AsyncWriteExt;

use crate::platform::state::DaemonState;

/// The orchestrator waits 8 seconds: the answer that there was no time must reach it before.
pub(crate) const DEADLINE: Duration = Duration::from_secs(7);
/// How often the tips are copied while a session is in a turn.
const KEEP_EVERY: Duration = Duration::from_secs(10);
/// How often the keeper looks whether a turn ended.
const LOOK_EVERY: Duration = Duration::from_secs(1);
/// One copy may not take longer.
const KEEP_LIMIT: Duration = Duration::from_secs(30);

const KEPT: &str = "refs/micold/saved/";

/// What is unsaved in `repositories` (label, project root). `saved` are commits known to be saved.
pub async fn check(repositories: Vec<(String, PathBuf)>, saved: Vec<String>) -> UnsavedWork {
    check_within(repositories, saved, DEADLINE).await
}

/// [`check`], read `within` that time.
pub(crate) async fn check_within(
    repositories: Vec<(String, PathBuf)>,
    saved: Vec<String>,
    within: Duration,
) -> UnsavedWork {
    let saved: Vec<String> = saved
        .into_iter()
        .filter(|id| id.len() >= 40 && id.bytes().all(|b| b.is_ascii_hexdigit()))
        .take(SAVED_IDS)
        .collect();
    let reads = repositories
        .iter()
        .map(|(label, root)| repository(label, root, &saved));
    match tokio::time::timeout(within, try_join_all(reads)).await {
        Ok(Ok(read)) => UnsavedWork::read(read),
        Ok(Err(error)) => {
            tracing::warn!(%error, "the unsaved work could not be read");
            UnsavedWork::unknown(Why::GitFailed)
        }
        Err(_) => UnsavedWork::unknown(Why::TimedOut),
    }
}

/// Remember the tips of `root`'s remote-tracking refs as saved.
pub async fn keep_saved(root: &Path) -> Result<(), String> {
    let refs = |prefix: &'static str| async move {
        let args = ["for-each-ref", "--format=%(objectname)", prefix];
        let text = git(root, &args, None).await?;
        Ok::<_, String>(text.lines().map(str::to_owned).collect::<BTreeSet<_>>())
    };
    let (tips, kept) = (refs("refs/remotes").await?, refs(KEPT).await?);
    let new: String = tips
        .difference(&kept)
        .map(|id| format!("update {KEPT}{id} {id}\n"))
        .collect();
    if new.is_empty() {
        return Ok(());
    }
    git(root, &["update-ref", "--stdin"], Some(new)).await?;
    Ok(())
}

/// Copy the tips of every project while a session is in a turn, and once more when one ended.
pub async fn keep(state: Arc<DaemonState>) {
    let mut look = tokio::time::interval(LOOK_EVERY);
    look.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut keeper = Keeper::default();
    loop {
        look.tick().await;
        if !keeper.is_due(state.sessions_in_turn(), std::time::Instant::now()) {
            continue;
        }
        for root in state.repository_roots() {
            match tokio::time::timeout(KEEP_LIMIT, keep_saved(&root)).await {
                Ok(Ok(())) => {}
                Ok(Err(error)) => tracing::debug!(%error, "pushed commits were not remembered"),
                Err(_) => tracing::debug!("pushed commits were not remembered in time"),
            }
        }
    }
}

/// When the keeper copies.
#[derive(Default)]
struct Keeper {
    in_turn: BTreeSet<micold_core::sessions::session::SessionId>,
    copied: Option<std::time::Instant>,
}

impl Keeper {
    fn is_due(
        &mut self,
        in_turn: BTreeSet<micold_core::sessions::session::SessionId>,
        now: std::time::Instant,
    ) -> bool {
        let ended = !self.in_turn.is_subset(&in_turn);
        let waited = self
            .copied
            .is_none_or(|at| now.duration_since(at) >= KEEP_EVERY);
        let due = ended || (!in_turn.is_empty() && waited);
        self.in_turn = in_turn;
        if due {
            self.copied = Some(now);
        }
        due
    }
}

/// One worktree of a repository.
struct Tree {
    path: PathBuf,
    head: Option<String>,
    bare: bool,
}

async fn repository(
    label: &str,
    root: &Path,
    saved: &[String],
) -> Result<RepositoryUnsaved, String> {
    if let Err(error) = keep_saved(root).await {
        // Without it a pushed commit may look unsaved, which keeps the pod.
        tracing::debug!(%error, "pushed commits were not remembered");
    }
    let listed = git(root, &["worktree", "list", "--porcelain", "-z"], None).await?;
    let trees = trees(&listed);
    let mut files = Vec::new();
    for tree in trees.iter().filter(|tree| !tree.bare) {
        // Its folder was deleted and git was not told: only its HEAD is left.
        let there = tree.path.try_exists().map_err(|e| e.to_string())?;
        if there {
            files.extend(files_of(root, tree, &trees).await?);
        }
    }
    let range = commit_range(&trees, known(root, saved).await?);
    let args = |first: &[&str]| -> Vec<String> {
        let first = first.iter().map(|a| (*a).to_owned());
        first.chain(range.iter().cloned()).collect()
    };
    let total = git(root, &args(&["rev-list", "--count"]), None).await?;
    let total: u32 = total
        .trim()
        .parse()
        .map_err(|_| "the commits were not counted".to_owned())?;
    let newest = format!("--max-count={COMMITS}");
    let log = args(&["log", "--format=%h%x00%s", &newest]);
    let commits = if total == 0 {
        Vec::new()
    } else {
        parse_log(&git(root, &log, None).await?)
    };
    let stashes = git(root, &["stash", "list", "-z", "--format=%gs"], None).await?;
    let stashes = entries(&stashes).map(str::to_owned).collect();
    Ok(RepositoryUnsaved::bounded(
        label, files, commits, total, stashes,
    ))
}

/// Those of `saved` that this repository has: git refuses a range that names a missing commit, and
/// must go on doing so for a branch whose commit is missing.
async fn known(root: &Path, saved: &[String]) -> Result<Vec<String>, String> {
    if saved.is_empty() {
        return Ok(Vec::new());
    }
    let asked = saved.join("\n") + "\n";
    let told = git(root, &["cat-file", "--batch-check"], Some(asked)).await?;
    let commits = told.lines().filter_map(|line| {
        let mut words = line.split(' ');
        let id = words.next()?;
        (words.next() == Some("commit")).then(|| id.to_owned())
    });
    Ok(commits.collect())
}

/// The commits of any local branch or worktree that are on no remote.
fn commit_range(trees: &[Tree], saved: Vec<String>) -> Vec<String> {
    let mut range = vec!["--branches".to_owned()];
    range.extend(trees.iter().filter_map(|tree| tree.head.clone()));
    range.extend(["--not".to_owned(), "--remotes".to_owned()]);
    range.push(format!("--glob={KEPT}*"));
    range.extend(saved);
    range.push("--".to_owned());
    range
}

fn entries(text: &str) -> impl Iterator<Item = &str> {
    text.split('\0').filter(|entry| !entry.is_empty())
}

/// The worktrees of `git worktree list --porcelain -z`.
fn trees(listed: &str) -> Vec<Tree> {
    let mut trees: Vec<Tree> = Vec::new();
    for line in entries(listed) {
        if let Some(path) = line.strip_prefix("worktree ") {
            trees.push(Tree {
                path: PathBuf::from(path),
                head: None,
                bare: false,
            });
        } else if let Some(tree) = trees.last_mut() {
            if let Some(head) = line.strip_prefix("HEAD ") {
                // All zeros: a branch without a commit.
                tree.head = (!head.bytes().all(|b| b == b'0')).then(|| head.to_owned());
            }
            tree.bare |= line == "bare";
        }
    }
    trees
}

/// The changed and untracked files of `tree`, those of a worktree inside `root` with its folder.
async fn files_of(root: &Path, tree: &Tree, trees: &[Tree]) -> Result<Vec<UnsavedFile>, String> {
    let args = [
        "status",
        "--porcelain=v1",
        "-z",
        "--untracked-files=all",
        "--no-renames",
        "--ignore-submodules=none",
    ];
    let status = git(&tree.path, &args, None).await?;
    let root = std::fs::canonicalize(root).map_err(|e| e.to_string())?;
    let files = entries(&status).filter_map(|entry| {
        let (state, path) = entry.split_at_checked(3)?;
        let whole = tree.path.join(path);
        // Another worktree of the repository inside this one is looked at by itself.
        let is_tree = trees.iter().any(|other| other.path == whole);
        let shown = whole.strip_prefix(&root).unwrap_or(Path::new(path));
        (!is_tree).then(|| UnsavedFile {
            path: shown.to_string_lossy().into_owned(),
            state: if state == "?? " {
                FileState::Untracked
            } else {
                FileState::Changed
            },
        })
    });
    Ok(files.collect())
}

/// `git -C <dir> <args>`: it takes no lock, asks no remote and runs no hook of the repository.
/// Killed when it is given up.
async fn git(
    dir: &Path,
    args: &[impl AsRef<std::ffi::OsStr>],
    input: Option<String>,
) -> Result<String, String> {
    let mut command = tokio::process::Command::new("git");
    command
        .arg("-C")
        .arg(dir)
        .args([
            "-c",
            "core.fsmonitor=false",
            "-c",
            "log.showSignature=false",
        ])
        .args(args)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    #[cfg(windows)]
    command.creation_flags(0x0800_0000);
    let mut child = command.spawn().map_err(|e| e.to_string())?;
    if let Some(mut stdin) = child.stdin.take() {
        let input = input.unwrap_or_default();
        stdin
            .write_all(input.as_bytes())
            .await
            .map_err(|e| e.to_string())?;
    }
    let output = child.wait_with_output().await.map_err(|e| e.to_string())?;
    if !output.status.success() {
        let said = String::from_utf8_lossy(&output.stderr).into_owned();
        return Err(format!("git failed: {}", said.trim()));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_keeper_copies_every_ten_seconds_in_a_turn_and_at_its_end() {
        let start = std::time::Instant::now();
        let at = |s: u64| start + Duration::from_secs(s);
        let one = BTreeSet::from([micold_core::sessions::session::SessionId::new()]);
        let none = BTreeSet::new;
        let mut keeper = Keeper::default();
        assert!(!keeper.is_due(none(), at(0)), "nobody works");
        assert!(keeper.is_due(one.clone(), at(1)));
        assert!(!keeper.is_due(one.clone(), at(10)));
        assert!(keeper.is_due(one.clone(), at(11)));
        assert!(keeper.is_due(none(), at(13)), "the turn ended");
        assert!(!keeper.is_due(none(), at(40)));
    }
}
