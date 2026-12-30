//! A coordinator's state area on this daemon (#2460 M1, FR-017 to FR-020; Refs #2453).
//!
//! One local git repository per coordinator at `<data_dir>/coordinator-areas/<coordinator id>/`
//! (branch `main`, one empty root commit), and the area is its worktree `.claude/worktrees/state`
//! on branch `state` (research R2). The runtime writes the layout once; then each settled change
//! is one commit ([`AreaWatch`], R4) and `ledger.md` is replaced only by
//! [`StateArea::write_ledger`]. Nothing is pushed: the repository has no remote. The area is
//! daemon state: it lives on the data directory's volume and may be lost with it (FR-020).
//!
//! Every function here runs `git` or touches the disk: call it off the async runtime.

mod files;

use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{mpsc, Arc};
use std::time::Duration;

/// The directory under the data directory that holds every coordinator's repository.
pub const AREAS_DIR: &str = "coordinator-areas";

/// The area's worktree directory name (`SessionLocation::Worktree`) and its branch.
pub const WORKTREE: &str = "state";

/// How long the area must be quiet before its changes are committed (R4).
pub const SETTLE: Duration = Duration::from_secs(2);

/// The wait before the watcher's first retry of a failed commit, and the longest one.
const RETRY_FIRST: Duration = Duration::from_millis(500);
const RETRY_CAP: Duration = Duration::from_secs(60);

/// The largest bundle sent to the orchestrator as a backup (#2460 M4, FR-022): 4 MiB, about
/// 5.4 MiB as base64 in the link's JSON control frame.
pub const BUNDLE_CAP: u64 = 4 * 1024 * 1024;

/// The mirror of the coordinator's unit rows, written by the runtime only (FR-017).
const LEDGER: &str = "ledger.md";

/// The author of the area's commits: the runtime, never the user's identity, so a daemon with no
/// git identity configured still commits.
const AUTHOR: [&str; 2] = [
    "user.name=micold coordinator runtime",
    "user.email=coordinator-runtime@micold.invalid",
];

/// One commit or bundle at a time on this daemon: the watcher and a ledger write may race for the
/// index, and a bundle's head must be the one its bytes hold.
static COMMITTING: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// One creation, repair or removal of an area at a time on this daemon: two starts of one area
/// must not remove each other's half-made repository.
static SHAPING: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// What [`StateArea::restore`] did (#2460 M5, contracts/link-protocol.md *Milestone 5*).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Restore {
    /// The area was made from the bundle; `head` is its `state` commit.
    Restored {
        /// The restored `state` commit.
        head: String,
    },
    /// An area was there and is left as it is; `head` is its `state` commit.
    Existing {
        /// The existing area's `state` commit.
        head: String,
    },
}

/// The ids of the coordinators that have an area under `data_dir`, sorted. Read at boot so each
/// gets its watcher again.
pub fn existing(data_dir: &Path) -> Vec<String> {
    let mut ids: Vec<String> = std::fs::read_dir(data_dir.join(AREAS_DIR))
        .map(|dir| {
            dir.flatten()
                .filter(|e| e.path().is_dir())
                .filter_map(|e| e.file_name().into_string().ok())
                .filter(|id| valid_id(id))
                .collect()
        })
        .unwrap_or_default();
    ids.sort();
    ids
}

/// Whether `cwd` is in a coordinator's state area under `data_dir`.
pub fn holds(data_dir: &Path, cwd: &Path) -> bool {
    cwd.starts_with(data_dir.join(AREAS_DIR))
}

/// The author variables of a session in a state area (#2816, FR-005): [`AUTHOR`], whatever author
/// a project, the daemon or its machine has.
pub fn author_env() -> Vec<(String, String)> {
    let [name, email] =
        AUTHOR.map(|setting| setting.split_once('=').map_or("", |(_, value)| value));
    micold_core::access::scoped_credential::git_env::identity_env(name, email)
        .into_iter()
        .collect()
}

/// Whether `id` can name a directory: no separator, no leading dot, not empty.
fn valid_id(id: &str) -> bool {
    !id.is_empty() && !id.starts_with('.') && !id.contains(['/', '\\', '\0']) && id.len() <= 128
}

/// The state area of one coordinator under one data directory.
#[derive(Debug, Clone)]
pub struct StateArea {
    coordinator: String,
    repo: PathBuf,
}

impl StateArea {
    /// The area of `coordinator` under `data_dir`, whether or not it exists. An id that cannot
    /// name a directory (a separator, a leading dot, empty) is `InvalidInput`.
    pub fn at(data_dir: &Path, coordinator: &str) -> io::Result<Self> {
        if !valid_id(coordinator) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("{coordinator:?} cannot name a state area"),
            ));
        }
        Ok(Self {
            coordinator: coordinator.to_string(),
            repo: data_dir.join(AREAS_DIR).join(coordinator),
        })
    }

    /// The coordinator's id.
    pub fn coordinator(&self) -> &str {
        &self.coordinator
    }

    /// The repository: the catalog project the area's session belongs to.
    pub fn repo(&self) -> &Path {
        &self.repo
    }

    /// The area itself: the repository's worktree `state`.
    pub fn worktree(&self) -> PathBuf {
        self.repo.join(".claude/worktrees").join(WORKTREE)
    }

    /// The coordinator's name, as the area was created with it.
    pub fn name(&self) -> Option<String> {
        let text = std::fs::read_to_string(self.worktree().join("coordinator.toml")).ok()?;
        let document: toml_edit::DocumentMut = text.parse().ok()?;
        document.get("name")?.as_str().map(str::to_owned)
    }

    /// Whether the area is there: its repository and its worktree.
    pub fn exists(&self) -> bool {
        self.repo.join(".git").is_dir() && self.worktree().join(".git").exists()
    }

    /// [`Self::exists`] once no creation, restore or removal of an area runs on this daemon
    /// (#2460 M5): a start that needs the area waits for a restore still running. **Blocking**.
    pub fn exists_once_shaped(&self) -> bool {
        let _one = SHAPING.lock().unwrap_or_else(|e| e.into_inner());
        self.exists()
    }

    /// Create the area if it is not there (FR-017) and answer whether it was created. One that
    /// is there is reused as it is, `name` included. One whose worktree is lost but whose branch
    /// `state` holds its history gets the worktree back, history kept. A creation that fails part
    /// way removes what it made, so the next try starts clean.
    pub fn ensure(&self, name: &str) -> io::Result<bool> {
        let _one = SHAPING.lock().unwrap_or_else(|e| e.into_inner());
        if self.exists() {
            return Ok(false);
        }
        if self.has_history() {
            self.repair()?;
            return Ok(false);
        }
        // A half-made area from an earlier failure, with no history, is not reused.
        self.remove_unshaped()?;
        self.create(name).inspect_err(|_| {
            let _ = self.remove_unshaped();
        })?;
        Ok(true)
    }

    /// Give the repository the runtime's author (#2888), so the coordinator's own `git commit`
    /// works with no identity on the machine. Local config: a global one is not touched, and an
    /// area that already has an author of its own keeps it.
    pub fn ensure_identity(&self) -> io::Result<()> {
        for pair in AUTHOR {
            let (key, value) = pair.split_once('=').expect("AUTHOR entries are key=value");
            let set = git(&self.repo, &["config", "--local", "--get", key]);
            if set.is_ok_and(|v| !v.trim().is_empty()) {
                continue;
            }
            git(&self.repo, &["config", "--local", key, value])?;
        }
        Ok(())
    }

    /// Whether the repository holds the branch `state`: the area's history.
    fn has_history(&self) -> bool {
        self.repo.join(".git").is_dir()
            && git(
                &self.repo,
                &["rev-parse", "--verify", "-q", "refs/heads/state"],
            )
            .is_ok()
    }

    /// Add the lost worktree again on its branch. What is left at its path without a `.git` link
    /// is moved aside beside it, not deleted.
    fn repair(&self) -> io::Result<()> {
        let worktree = self.worktree();
        if worktree.exists() {
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos());
            std::fs::rename(&worktree, worktree.with_extension(format!("lost-{stamp}")))?;
        }
        git(&self.repo, &["worktree", "prune"])?;
        git(
            &self.repo,
            &["worktree", "add", "-q", utf8(&worktree)?, WORKTREE],
        )?;
        Ok(())
    }

    fn create(&self, name: &str) -> io::Result<()> {
        std::fs::create_dir_all(&self.repo)?;
        git(&self.repo, &["init", "-q", "-b", "main"])?;
        // The worktrees live inside the repository; git must not see them as its own files.
        let info = self.repo.join(".git/info");
        std::fs::create_dir_all(&info)?;
        std::fs::write(info.join("exclude"), ".claude/\n")?;
        git(
            &self.repo,
            &[
                "commit",
                "-q",
                "--allow-empty",
                "-m",
                "Create the repository",
            ],
        )?;
        let worktree = self.worktree();
        git(
            &self.repo,
            &["worktree", "add", "-q", "-b", WORKTREE, utf8(&worktree)?],
        )?;
        std::fs::write(worktree.join("memory.md"), "")?;
        std::fs::write(worktree.join("decisions.md"), "")?;
        std::fs::create_dir_all(worktree.join("notes"))?;
        std::fs::write(worktree.join("notes/.keep"), "")?;
        std::fs::write(worktree.join(LEDGER), "")?;
        std::fs::write(
            worktree.join("coordinator.toml"),
            coordinator_toml(&self.coordinator, name),
        )?;
        self.commit_with("Create the state area")?;
        Ok(())
    }

    /// Replace `ledger.md` with `content` and commit it as its own change (FR-017). `NotFound`
    /// when the area is not there; nothing is created then.
    pub fn write_ledger(&self, content: &str) -> io::Result<()> {
        if !self.exists() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!("no state area for {}", self.coordinator),
            ));
        }
        std::fs::write(self.worktree().join(LEDGER), content)?;
        self.commit_with("Update ledger.md")?;
        Ok(())
    }

    /// Commit every change in the area as one commit whose subject names the changed paths
    /// (FR-019). `Ok(false)` when there was nothing to commit.
    pub fn commit_changes(&self) -> io::Result<bool> {
        self.commit(subject_naming)
    }

    fn commit_with(&self, subject: &str) -> io::Result<bool> {
        self.commit(|_| subject.to_string())
    }

    /// Stage everything and, when anything is staged, commit it with the subject `subject` makes
    /// of the staged paths.
    fn commit(&self, subject: impl FnOnce(&[&str]) -> String) -> io::Result<bool> {
        let _one = COMMITTING.lock().unwrap_or_else(|e| e.into_inner());
        self.commit_locked(subject)
    }

    /// [`Self::commit`] with [`COMMITTING`] held by the caller.
    fn commit_locked(&self, subject: impl FnOnce(&[&str]) -> String) -> io::Result<bool> {
        let worktree = self.worktree();
        git(&worktree, &["add", "-A"])?;
        let staged = git(&worktree, &["diff", "--cached", "--name-only"])?;
        let paths: Vec<&str> = staged.lines().filter(|l| !l.is_empty()).collect();
        if paths.is_empty() {
            return Ok(false);
        }
        git(&worktree, &["commit", "-q", "-m", &subject(&paths)])?;
        Ok(true)
    }

    /// The area's repository as one `git bundle` of every local branch, with history, and the
    /// `state` head (#2460 M4, FR-022). Over `cap` bytes it keeps only the head and the size: the
    /// over-cap notice. **Blocking**; one bundle or commit at a time on this daemon.
    pub fn bundle(&self, cap: u64) -> io::Result<AreaBundle> {
        let _one = COMMITTING.lock().unwrap_or_else(|e| e.into_inner());
        let head = self.state_head()?;
        let bytes = git_bytes(&self.repo, &["bundle", "create", "-", "--branches"])?;
        let size = bytes.len() as u64;
        Ok(AreaBundle {
            head,
            size,
            bytes: (size <= cap).then_some(bytes),
        })
    }

    /// Restore the area from `bundle`, the orchestrator's backup (#2460 M5, FR-024): every branch
    /// with its history, then the `state` worktree on its branch. An area that is there (or whose
    /// lost worktree [`Self::ensure`] would add again) is left as it is and named by its head. A
    /// bundle that does not verify or fetch is `InvalidData`, and nothing is left. **Blocking**;
    /// holds [`SHAPING`] for the whole restore, so a session start waits for it.
    pub fn restore(&self, bundle: &[u8]) -> io::Result<Restore> {
        let _one = SHAPING.lock().unwrap_or_else(|e| e.into_inner());
        if self.exists() || self.has_history() {
            if !self.exists() {
                self.repair()?;
            }
            return Ok(Restore::Existing {
                head: self.state_head()?,
            });
        }
        self.remove_unshaped()?;
        let head = self.restore_unshaped(bundle).inspect_err(|_| {
            let _ = self.remove_unshaped();
        })?;
        Ok(Restore::Restored { head })
    }

    /// [`Self::restore`] into no repository, [`SHAPING`] held by the caller.
    fn restore_unshaped(&self, bundle: &[u8]) -> io::Result<String> {
        std::fs::create_dir_all(&self.repo)?;
        git(&self.repo, &["init", "-q", "-b", "main"])?;
        let info = self.repo.join(".git/info");
        std::fs::create_dir_all(&info)?;
        std::fs::write(info.join("exclude"), ".claude/\n")?;
        let file = self.repo.join(".git/restore.bundle");
        std::fs::write(&file, bundle)?;
        let invalid = |e: io::Error| io::Error::new(io::ErrorKind::InvalidData, e.to_string());
        git(&self.repo, &["bundle", "verify", "-q", utf8(&file)?]).map_err(invalid)?;
        git(
            &self.repo,
            &[
                "fetch",
                "-q",
                "--update-head-ok",
                utf8(&file)?,
                "refs/heads/*:refs/heads/*",
            ],
        )
        .map_err(invalid)?;
        std::fs::remove_file(&file)?;
        if !self.has_history() {
            return Err(invalid(io::Error::other(
                "the bundle holds no branch state",
            )));
        }
        git(&self.repo, &["reset", "-q", "--hard", "main"])?;
        self.repair()?;
        self.state_head()
    }

    /// The commit of branch `state`.
    fn state_head(&self) -> io::Result<String> {
        Ok(
            git(&self.repo, &["rev-parse", "--verify", "refs/heads/state"])?
                .trim()
                .to_owned(),
        )
    }

    /// Delete the area: its worktree and its repository (FR-020). An absent area is a success.
    pub fn remove(&self) -> io::Result<()> {
        let _one = SHAPING.lock().unwrap_or_else(|e| e.into_inner());
        self.remove_unshaped()
    }

    /// [`Self::remove`] with [`SHAPING`] held by the caller.
    fn remove_unshaped(&self) -> io::Result<()> {
        match std::fs::remove_dir_all(&self.repo) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }

    /// Commit each settled change of the area until the returned watch is dropped (FR-019, R4);
    /// each commit marks the area in `dirty`, so its backup is sent (#2460 M4, FR-022).
    pub fn watch(&self, dirty: &Arc<DirtyAreas>) -> io::Result<AreaWatch> {
        use notify::{RecursiveMode, Watcher};
        let (tx, rx) = mpsc::channel::<()>();
        let worktree = self.worktree();
        let mut watcher =
            notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
                // Reads are events too; git's own reads while committing must not wake it again.
                if matches!(&event, Ok(e) if !e.kind.is_access() && !only_git(&e.paths)) {
                    let _ = tx.send(());
                }
            })
            .map_err(io::Error::other)?;
        watcher
            .watch(&worktree, RecursiveMode::Recursive)
            .map_err(io::Error::other)?;
        let (area, dirty) = (self.clone(), Arc::clone(dirty));
        std::thread::Builder::new()
            .name(format!("state-area-{}", self.coordinator))
            .spawn(move || settle_and_commit(&area, &rx, &dirty))?;
        Ok(AreaWatch { _watcher: watcher })
    }
}

/// Why a coordinator session was not started in its area (`CoordinatorSessionStart`).
#[derive(Debug)]
pub enum StartRefusal {
    /// `require_existing_area` and the area is not there: nothing was created (R9).
    AreaMissing,
    /// The coordinator id cannot name a directory.
    InvalidId(io::Error),
    /// This daemon has no data directory to keep areas in.
    NoDataDir,
    /// Creating the area or registering its project failed.
    Io(io::Error),
    /// The catalog refused the session: [`crate::platform::catalog::CreateSessionError::Occupied`] when a
    /// session is in the area already (FR-018).
    Create(crate::platform::catalog::CreateSessionError),
}

/// A coordinator session started in its area.
#[derive(Debug, Clone, Copy)]
pub struct Started {
    /// The new session.
    pub session: micold_core::sessions::session::SessionId,
    /// The area was created by this start (FR-017).
    pub area_created: bool,
}

/// One bundle of an area (#2460 M4, FR-022): what `ClientMsg::CoordinatorAreaBundle` carries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AreaBundle {
    /// The commit of branch `state`.
    pub head: String,
    /// The bundle's length in bytes.
    pub size: u64,
    /// The bundle, `None` when `size` is over the cap.
    pub bytes: Option<Vec<u8>>,
}

/// The areas with a commit not yet backed up (#2460 M4, FR-022): every commit marks its area, and
/// the link's backup sender takes the marks. One for the whole daemon, no task per area.
#[derive(Debug, Default)]
pub struct DirtyAreas {
    marked: std::sync::Mutex<BTreeSet<String>>,
    wake: tokio::sync::Notify,
}

impl DirtyAreas {
    /// `coordinator`'s area has a new commit.
    pub fn mark(&self, coordinator: &str) {
        self.marked
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(coordinator.to_owned());
        self.wake.notify_one();
    }

    /// The areas marked since the last take, now unmarked.
    pub fn take(&self) -> BTreeSet<String> {
        std::mem::take(&mut *self.marked.lock().unwrap_or_else(|e| e.into_inner()))
    }

    /// Resolves once an area is marked after the last wake (at once when one already was).
    pub async fn changed(&self) {
        self.wake.notified().await;
    }
}

/// Watches one area while held; dropping it stops the watcher and ends its commit thread.
pub struct AreaWatch {
    _watcher: notify::RecommendedWatcher,
}

impl std::fmt::Debug for AreaWatch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("AreaWatch")
    }
}

/// Wait for a change, then for [`SETTLE`] of quiet, then commit; until the watcher is dropped. A
/// failed commit is tried again without a new change (#3041): another `git` in the area, such as
/// the coordinator's own `status`, holds the index lock for a moment. The wait doubles up to
/// [`RETRY_CAP`], so a lock left behind is not spun on.
fn settle_and_commit(area: &StateArea, changes: &mpsc::Receiver<()>, dirty: &DirtyAreas) {
    // The wait before a failed commit is tried again; `None` when the last one did not fail.
    let mut retry: Option<Duration> = None;
    loop {
        let woken = match retry {
            None => changes
                .recv()
                .map_err(|_| mpsc::RecvTimeoutError::Disconnected),
            Some(wait) => changes.recv_timeout(wait),
        };
        match woken {
            Ok(()) => loop {
                match changes.recv_timeout(SETTLE) {
                    Ok(()) => continue,
                    Err(mpsc::RecvTimeoutError::Timeout) => break,
                    Err(mpsc::RecvTimeoutError::Disconnected) => return,
                }
            },
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
        }
        if !area.exists() {
            return;
        }
        match area.commit_changes() {
            Ok(committed) => {
                retry = None;
                if committed {
                    dirty.mark(&area.coordinator);
                }
            }
            Err(e) => {
                retry = Some(retry.map_or(RETRY_FIRST, |wait| (wait * 2).min(RETRY_CAP)));
                tracing::warn!(coordinator = %area.coordinator, error = %e, "the state area change was not committed yet");
            }
        }
    }
}

/// Whether every path of an event is the worktree's `.git` link file.
fn only_git(paths: &[PathBuf]) -> bool {
    !paths.is_empty()
        && paths
            .iter()
            .all(|p| p.components().any(|c| c.as_os_str() == ".git"))
}

/// `Update a, b and 3 more`: the changed paths, at most three named.
fn subject_naming(paths: &[&str]) -> String {
    const NAMED: usize = 3;
    let named = paths[..paths.len().min(NAMED)].join(", ");
    match paths.len().saturating_sub(NAMED) {
        0 => format!("Update {named}"),
        more => format!("Update {named} and {more} more"),
    }
}

fn coordinator_toml(id: &str, name: &str) -> String {
    let mut doc = toml_edit::DocumentMut::new();
    doc["id"] = toml_edit::value(id);
    doc["name"] = toml_edit::value(name);
    doc.to_string()
}

/// `path` as text for a `git` argument.
fn utf8(path: &Path) -> io::Result<&str> {
    path.to_str().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "the data directory is not UTF-8",
        )
    })
}

/// Run `git` in `dir` as the runtime, with no hook and no signing; its stdout on success.
fn git(dir: &Path, args: &[&str]) -> io::Result<String> {
    git_bytes(dir, args).map(|out| String::from_utf8_lossy(&out).into_owned())
}

/// [`git`], its stdout as bytes.
fn git_bytes(dir: &Path, args: &[&str]) -> io::Result<Vec<u8>> {
    let mut command = Command::new("git");
    command.arg("-C").arg(dir);
    for setting in AUTHOR
        .iter()
        .chain(&["commit.gpgsign=false", "core.hooksPath=/dev/null"])
    {
        command.args(["-c", setting]);
    }
    let out = command
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(std::process::Stdio::null())
        .output()?;
    if !out.status.success() {
        return Err(io::Error::other(format!(
            "git {}: {}",
            args.first().copied().unwrap_or_default(),
            String::from_utf8_lossy(&out.stderr).trim()
        )));
    }
    Ok(out.stdout)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_subject_names_at_most_three_paths() {
        assert_eq!(subject_naming(&["a"]), "Update a");
        assert_eq!(
            subject_naming(&["a", "b", "c", "d", "e"]),
            "Update a, b, c and 2 more"
        );
    }

    /// Review A F2: an area whose worktree went missing keeps its committed history; only the
    /// worktree is added again.
    #[test]
    fn a_lost_worktree_is_added_again_and_the_history_kept() {
        let data = tempfile::tempdir().unwrap();
        let area = StateArea::at(data.path(), "c-1").unwrap();
        assert!(area.ensure("Planner").unwrap());
        std::fs::write(area.worktree().join("memory.md"), "kept\n").unwrap();
        assert!(area.commit_changes().unwrap());
        std::fs::remove_dir_all(area.worktree()).unwrap();
        assert!(!area.exists());

        assert!(!area.ensure("Planner").unwrap(), "repaired, not created");
        assert!(area.exists());
        assert_eq!(
            std::fs::read_to_string(area.worktree().join("memory.md")).unwrap(),
            "kept\n"
        );
    }

    /// #2888: the coordinator's own `git commit` in the worktree works on a machine with no git
    /// identity, for a new area and for one made before the author was set.
    #[test]
    fn the_coordinators_own_commit_works_with_no_identity_on_the_machine() {
        let data = tempfile::tempdir().unwrap();
        let area = StateArea::at(data.path(), "c-1").unwrap();
        area.ensure("Planner").unwrap();
        git(
            area.repo(),
            &["config", "--local", "--unset-all", "user.name"],
        )
        .ok();
        git(
            area.repo(),
            &["config", "--local", "--unset-all", "user.email"],
        )
        .ok();
        let commit = || {
            std::fs::write(area.worktree().join("memory.md"), "x\n").unwrap();
            let run = |args: &[&str]| {
                Command::new("git")
                    .arg("-C")
                    .arg(area.worktree())
                    .args(args)
                    .env("GIT_CONFIG_GLOBAL", "/dev/null")
                    .env("GIT_CONFIG_NOSYSTEM", "1")
                    .env("GIT_CONFIG_COUNT", "1")
                    .env("GIT_CONFIG_KEY_0", "user.useConfigOnly")
                    .env("GIT_CONFIG_VALUE_0", "true")
                    .env_remove("GIT_AUTHOR_NAME")
                    .env_remove("GIT_AUTHOR_EMAIL")
                    .env_remove("GIT_COMMITTER_NAME")
                    .env_remove("GIT_COMMITTER_EMAIL")
                    .env_remove("EMAIL")
                    .output()
                    .unwrap()
            };
            run(&["add", "memory.md"]);
            run(&["commit", "-q", "-m", "mine"])
        };
        assert!(!commit().status.success(), "no author before");
        area.ensure_identity().unwrap();
        let out = commit();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let author = git(&area.worktree(), &["log", "-1", "--format=%an <%ae>"]).unwrap();
        assert_eq!(
            author.trim(),
            "micold coordinator runtime <coordinator-runtime@micold.invalid>"
        );
        git(area.repo(), &["config", "--local", "user.name", "mine"]).unwrap();
        area.ensure_identity().unwrap();
        assert_eq!(
            git(area.repo(), &["config", "--local", "user.name"])
                .unwrap()
                .trim(),
            "mine"
        );
    }

    /// Review A F6: concurrent starts of one area make it once and none removes another's.
    #[test]
    fn concurrent_ensures_make_the_area_once() {
        let data = tempfile::tempdir().unwrap();
        let area = StateArea::at(data.path(), "c-1").unwrap();
        let created: Vec<bool> = std::thread::scope(|scope| {
            let runs: Vec<_> = (0..6)
                .map(|_| scope.spawn(|| area.ensure("Planner").unwrap()))
                .collect();
            runs.into_iter().map(|run| run.join().unwrap()).collect()
        });
        assert_eq!(created.iter().filter(|c| **c).count(), 1, "{created:?}");
        assert!(area.exists());
    }

    #[test]
    fn the_toml_quotes_the_name() {
        let toml = coordinator_toml("c-1", "say \"hi\"");
        let parsed: toml_edit::DocumentMut = toml.parse().unwrap();
        assert_eq!(parsed["name"].as_str(), Some("say \"hi\""));
    }
}
