//! Projects added by GitHub URL (#2081): the clone ledger (`clones.json`), the failure classes
//! clients see, and the startup recovery. A project whose clone is not ready has an entry here;
//! a ready one has none (data-model.md *Clone ledger*).

use std::collections::{BTreeMap, HashMap};
use std::io;
use std::path::{Path, PathBuf};

use micold_core::platform::protocol::messages::ErrorKind;
use micold_core::trackers::github_url::{parse_github_url, RepoIdentity};
use micold_core::workspaces::project_identity::ProjectIdentity;

use crate::platform::state::DaemonState;
use crate::workspaces::repo_clone::CancelToken;
use micold_core::platform::protocol::messages::{
    CloneFailureWire, CloneReasonWire, CloneStateWire,
};
use serde::{Deserialize, Serialize};

/// The ledger's file name, beside `projects.json`.
pub const LEDGER_FILE: &str = "clones.json";

const LEDGER_VERSION: u32 = 1;

/// One clone that is not ready.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    /// `<clone_root>/<owner>/<repo>`, the project's path.
    pub dest: PathBuf,
    /// Cloning or failed.
    pub state: CloneStateWire,
}

/// `clones.json`: every clone not ready, by `owner/repo`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ledger {
    /// The file's format.
    pub version: u32,
    /// By `owner/repo`.
    pub entries: BTreeMap<String, Entry>,
}

impl Default for Ledger {
    fn default() -> Self {
        Self {
            version: LEDGER_VERSION,
            entries: BTreeMap::new(),
        }
    }
}

impl Ledger {
    /// The ledger at `file`; empty when absent or unreadable (an unreadable one is logged).
    pub fn load(file: &Path) -> Self {
        match std::fs::read_to_string(file) {
            Ok(text) => serde_json::from_str(&text).unwrap_or_else(|err| {
                tracing::warn!(file = %file.display(), %err, "unreadable clone ledger, starting empty");
                Self::default()
            }),
            Err(_) => Self::default(),
        }
    }

    /// Write the ledger to `file` atomically (temp + rename), as `projects.json` is.
    pub fn save(&self, file: &Path) -> io::Result<()> {
        let json = serde_json::to_string_pretty(self)
            .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))?;
        micold_core::workspaces::store::write_atomic(file, &json)
    }

    /// The state of the project at `path`, when its clone is not ready.
    pub fn state_of(&self, path: &Path) -> Option<&CloneStateWire> {
        self.entries
            .values()
            .find(|e| e.dest == path)
            .map(|e| &e.state)
    }

    /// Record `repo` cloning into `dest`.
    pub fn start(&mut self, repo: &RepoIdentity, dest: PathBuf) {
        let state = CloneStateWire::Cloning {
            repo: repo.to_string(),
        };
        self.entries.insert(repo.to_string(), Entry { dest, state });
    }

    /// Record `repo` failed for `reason`.
    pub fn fail(&mut self, repo: &RepoIdentity, reason: CloneReasonWire) {
        if let Some(entry) = self.entries.get_mut(&repo.to_string()) {
            entry.state = CloneStateWire::Failed {
                repo: repo.to_string(),
                reason,
            };
        }
    }

    /// Startup (FR-005, FR-013): a clone the daemon was running when it stopped is
    /// `failed(interrupted)`; an entry whose project the catalog no longer has is dropped.
    pub fn recover(&mut self, known: impl Fn(&Path) -> bool) {
        self.entries.retain(|_, e| known(&e.dest));
        for entry in self.entries.values_mut() {
            if let CloneStateWire::Cloning { repo } = &entry.state {
                entry.state = CloneStateWire::Failed {
                    repo: repo.clone(),
                    reason: CloneReasonWire::Interrupted,
                };
            }
        }
    }
}

/// Where `repo` is cloned under `root`.
pub fn dest_of(root: &Path, repo: &RepoIdentity) -> PathBuf {
    root.join(repo.owner()).join(repo.repo())
}

/// Delete every `.partial-*` directory one level under each owner directory of `root` (FR-013),
/// or only those of `repo` when given. Returns how many were removed.
pub fn sweep_partials(root: &Path, repo: Option<&RepoIdentity>) -> usize {
    let owners: Vec<PathBuf> = match repo {
        Some(repo) => vec![root.join(repo.owner())],
        None => std::fs::read_dir(root)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect(),
    };
    let prefix = repo.map_or_else(
        || ".partial-".to_owned(),
        |r| format!(".partial-{}-", r.repo()),
    );
    let mut removed = 0;
    for owner in owners {
        for entry in std::fs::read_dir(&owner).into_iter().flatten().flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with(&prefix) && std::fs::remove_dir_all(entry.path()).is_ok() {
                removed += 1;
            }
        }
    }
    removed
}

/// The class a client sees for a clone failure (FR-007, FR-014): never git's words.
pub fn reason_of(failure: &CloneFailureWire) -> CloneReasonWire {
    match failure {
        CloneFailureWire::AuthRequired => CloneReasonWire::NotFoundOrNoAccess,
        CloneFailureWire::DiskFull => CloneReasonWire::DiskFull,
        CloneFailureWire::Unreachable => CloneReasonWire::Unreachable,
        CloneFailureWire::Other(text) if text.to_lowercase().contains("not found") => {
            CloneReasonWire::NotFoundOrNoAccess
        }
        CloneFailureWire::Other(_) => CloneReasonWire::Other,
    }
}

/// `text` with every URL's credentials and any GitHub token removed, for the daemon's log
/// (research R5).
pub fn scrub(text: &str) -> String {
    text.split_inclusive(char::is_whitespace)
        .map(|word| {
            let bare = word.trim_end();
            let token = ["ghp_", "gho_", "ghu_", "ghs_", "ghr_", "github_pat_"]
                .iter()
                .any(|p| bare.contains(p));
            let scrubbed = if token {
                "[redacted]".to_owned()
            } else if let Some((scheme, rest)) = bare.split_once("://") {
                let authority = &rest[..rest.find('/').unwrap_or(rest.len())];
                match authority.rfind('@') {
                    Some(at) => format!("{scheme}://[redacted]@{}", &rest[at + 1..]),
                    None => bare.to_owned(),
                }
            } else {
                bare.to_owned()
            };
            format!("{scrubbed}{}", &word[bare.len()..])
        })
        .collect()
}

/// The daemon's clones by URL: the ledger, the file it is kept in, and the running jobs.
#[derive(Default)]
pub struct Clones {
    ledger: Ledger,
    file: Option<PathBuf>,
    jobs: HashMap<String, CancelToken>,
    /// The clone root set at startup; `storage.clone_root` as it is now when none.
    root: Option<PathBuf>,
    /// Where clones come from; GitHub when none (a test points it at local bare repositories).
    base: Option<String>,
    /// The `micold-daemon` binary a task's git runs as its credential helper; this process's own
    /// executable when none (a test points it at the built daemon).
    helper: Option<PathBuf>,
}

impl Clones {
    /// The ledger at `file` (none: kept in memory only).
    pub fn load(file: Option<PathBuf>) -> Self {
        let ledger = file.as_deref().map(Ledger::load).unwrap_or_default();
        Self {
            ledger,
            file,
            ..Self::default()
        }
    }

    /// The state of the project at `path`, when its clone is not ready.
    pub fn state_of(&self, path: &Path) -> Option<&CloneStateWire> {
        self.ledger.state_of(path)
    }

    fn persist(&self) {
        if let Some(file) = &self.file {
            if let Err(err) = self.ledger.save(file) {
                tracing::warn!(file = %file.display(), %err, "could not save the clone ledger");
            }
        }
    }

    /// Startup (FR-005, FR-013): run [`Ledger::recover`] against the catalog's paths, sweep every
    /// `.partial-*` under `root`, and save.
    pub fn recover(&mut self, known: impl Fn(&Path) -> bool, root: Option<&Path>) {
        self.root = root.map(Path::to_path_buf);
        self.ledger.recover(known);
        if let Some(root) = root {
            let swept = sweep_partials(root, None);
            if swept > 0 {
                tracing::info!(swept, "removed partial clones left by the last run");
            }
        }
        self.persist();
    }

    /// Clone from `base` instead of GitHub (tests).
    pub fn set_base(&mut self, base: String) {
        self.base = Some(base);
    }

    /// Use `helper` as the credential helper binary of a task's git (tests).
    pub fn set_helper(&mut self, helper: PathBuf) {
        self.helper = Some(helper);
    }

    /// The forge base the clones and the task helper use: GitHub unless a test set another.
    pub fn base_or_github(&self) -> String {
        self.base.clone().unwrap_or_else(forge_base)
    }

    fn root(&self) -> Option<PathBuf> {
        self.root
            .clone()
            .or_else(crate::workspaces::repo_clone::configured_root)
    }
}

/// The environment variable that points the daemon's git at a forge other than GitHub: the kind
/// e2e's fake GitHub (#2126 M7), the way `MICOLD_GITHUB_API_URL` does for the orchestrator's reads.
pub const GIT_URL_ENV: &str = "MICOLD_GITHUB_GIT_URL";

/// The forge base for `configured` (the value of [`GIT_URL_ENV`]): GitHub when unset or blank.
pub fn forge_base_from(configured: Option<&str>) -> String {
    configured
        .map(|v| v.trim().trim_end_matches('/'))
        .filter(|v| !v.is_empty())
        .map_or_else(
            || micold_core::access::scoped_credential::GITHUB_BASE.to_owned(),
            str::to_owned,
        )
}

/// [`forge_base_from`] the process environment.
pub fn forge_base() -> String {
    forge_base_from(std::env::var(GIT_URL_ENV).ok().as_deref())
}

/// The identity a project cloned from `repo` has from the start (FR-009).
pub fn identity_of(repo: &RepoIdentity) -> ProjectIdentity {
    ProjectIdentity::new(format!("remote:github.com/{repo}"))
        .expect("a remote identity is well formed")
}

/// Why `ProjectAddUrl` was refused.
#[derive(Debug)]
pub enum Refusal {
    /// Not a GitHub repository URL.
    InvalidUrl,
    /// No clone root configured.
    NoCloneRoot,
    /// The project is being removed: its clone is still stopping. Retry shortly.
    Busy,
    /// The project could not be registered.
    Io(io::Error),
}

impl Refusal {
    /// The error kind and message the client gets.
    pub fn wire(&self) -> (ErrorKind, String) {
        match self {
            Self::InvalidUrl => (ErrorKind::InvalidUrl, "not a GitHub repository URL".into()),
            Self::NoCloneRoot => (
                ErrorKind::NoCloneRoot,
                "this daemon has no clone root configured".into(),
            ),
            Self::Busy => (
                ErrorKind::Busy,
                "the project is still being removed; try again".into(),
            ),
            Self::Io(err) => (
                ErrorKind::IoFailed,
                format!("could not add the project: {err}"),
            ),
        }
    }
}

/// What [`register`] did.
pub enum Registered {
    /// The project was already there (cloned, path-added, or cloning): nothing started.
    Present(ProjectIdentity),
    /// A clone job must run: the project is registered `cloning`.
    Started(Job),
}

/// A clone to run.
pub struct Job {
    repo: RepoIdentity,
    root: PathBuf,
    dest: PathBuf,
    cancel: CancelToken,
    base: String,
    /// The task this clone runs for, when a work order sent it with a token (#2126 M5b, FR-011):
    /// its git asks the task's socket, and nothing else.
    task: Option<(crate::access::task_tokens::TaskEnv, PathBuf)>,
}

impl Job {
    /// This job running for `task`, whose helper is `helper` (FR-011).
    #[must_use]
    pub fn for_task(mut self, task: crate::access::task_tokens::TaskEnv, helper: PathBuf) -> Self {
        self.task = Some((task, helper));
        self
    }

    /// The daemon binary a task's git uses as its helper: the configured one, else this process.
    pub fn helper_of(state: &DaemonState) -> PathBuf {
        state
            .with_clones(|clones, _| clones.helper.clone())
            .or_else(|| std::env::current_exe().ok())
            .unwrap_or_else(|| PathBuf::from("micold-daemon"))
    }

    /// The project's path.
    pub fn dest(&self) -> &Path {
        &self.dest
    }

    /// The project's identity.
    pub fn identity(&self) -> ProjectIdentity {
        identity_of(&self.repo)
    }
}

/// Handle `ProjectAddUrl` up to the clone (FR-003, FR-009, FR-010): refuse a bad URL or a missing
/// root, return a project already known by its identity, else register it `cloning`.
/// **Blocking**: it reads every project's identity.
pub fn register(state: &DaemonState, url: &str) -> Result<Registered, Refusal> {
    let repo = parse_github_url(url).map_err(|_| Refusal::InvalidUrl)?;
    let (root, base) = state.with_clones(|clones, _| (clones.root(), clones.base_or_github()));
    let root = root.ok_or(Refusal::NoCloneRoot)?;
    std::fs::create_dir_all(&root).map_err(Refusal::Io)?;
    let root = std::fs::canonicalize(&root).map_err(Refusal::Io)?;
    let identity = identity_of(&repo);
    let present =
        state.catalog_snapshot().projects.into_iter().any(|p| {
            p.identity == identity && !matches!(p.clone, Some(CloneStateWire::Failed { .. }))
        });
    if present {
        return Ok(Registered::Present(identity));
    }
    let dest = dest_of(&root, &repo);
    state.with_clones(|clones, catalog| {
        let key = repo.to_string();
        if clones.jobs.contains_key(&key) {
            // A job without an entry is a forgotten project whose clone is still stopping.
            return if clones.ledger.entries.contains_key(&key) {
                Ok(Registered::Present(identity.clone()))
            } else {
                Err(Refusal::Busy)
            };
        }
        let cancel = CancelToken::new();
        clones.ledger.start(&repo, dest.clone());
        clones.jobs.insert(key, cancel.clone());
        clones.persist();
        catalog
            .add_project(
                &dest,
                &micold_core::workspaces::fs_scan::StdFolderScanner::new(),
            )
            .map_err(Refusal::Io)?;
        Ok(Registered::Started(Job {
            repo: repo.clone(),
            root: root.clone(),
            dest: dest.clone(),
            cancel,
            base: base.clone(),
            task: None,
        }))
    })
}

/// Run `job`'s clone and settle the ledger: dropped on success (the project rescanned), `failed`
/// with a class otherwise, git's words only in the daemon's log, scrubbed (FR-007, FR-014). A
/// project removed meanwhile has its directory deleted. **Blocking.**
pub fn run(state: &DaemonState, job: &Job) {
    let outcome = clone_outcome(state, job);
    settle_job(state, job, &outcome);
}

/// The clone itself: the task's socket for a work order's job, else the per-daemon token or `gh`.
fn clone_outcome(
    state: &DaemonState,
    job: &Job,
) -> Result<PathBuf, micold_core::platform::protocol::messages::CloneFailureWire> {
    if let Some((task, helper)) = &job.task {
        let (config, env) =
            crate::access::credential_config::task_git_child(&job.base, helper, task);
        return crate::workspaces::repo_clone::ensure_clone_with(
            &job.root,
            &job.base,
            &job.repo,
            &crate::workspaces::repo_clone::CloneAuth::Task { config, env },
            &job.cancel,
        );
    }
    let gh = micold_core::trackers::github::locate_gh_on_host(
        None,
        &std::env::var("PATH").unwrap_or_default(),
    );
    let stored = state
        .github_tokens_dir()
        .filter(|dir| micold_core::trackers::github_tokens::active_entry(dir).is_some())
        .map(|dir| micold_core::trackers::github_tokens::token_path(&dir));
    crate::workspaces::repo_clone::ensure_clone_github(
        &job.root,
        &job.base,
        &job.repo,
        gh.as_deref(),
        stored.as_deref(),
        &job.cancel,
    )
}

/// Settle the ledger with `outcome`.
fn settle_job(
    state: &DaemonState,
    job: &Job,
    outcome: &Result<PathBuf, micold_core::platform::protocol::messages::CloneFailureWire>,
) {
    let key = job.repo.to_string();
    let forgotten = state.with_clones(|clones, catalog| {
        clones.jobs.remove(&key);
        if !clones.ledger.entries.contains_key(&key) {
            return true;
        }
        match outcome {
            Ok(_) => {
                clones.ledger.entries.remove(&key);
                if let Err(err) = catalog.rescan_project(
                    &job.dest,
                    &micold_core::workspaces::fs_scan::StdFolderScanner::new(),
                ) {
                    tracing::warn!(%err, "could not record the cloned project");
                }
            }
            Err(failure) => {
                tracing::warn!(
                    repo = %key,
                    error = %scrub(&crate::workspaces::repo_clone::describe(failure)),
                    "clone by URL failed"
                );
                clones.ledger.fail(&job.repo, reason_of(failure));
            }
        }
        clones.persist();
        false
    });
    if forgotten {
        remove_files(&job.root, &job.repo, &job.dest);
    }
}

fn remove_files(root: &Path, repo: &RepoIdentity, dest: &Path) {
    if dest.exists() {
        if let Err(err) = std::fs::remove_dir_all(dest) {
            tracing::warn!(dest = %dest.display(), %err, "could not delete a removed clone");
        }
    }
    sweep_partials(root, Some(repo));
}

/// `ProjectRemove` of a project whose clone is not ready (FR-008): cancel its job, drop its entry
/// and delete its directory and partial clones. A ready or path-added project is untouched.
/// Call before the catalog forgets it.
pub fn forget(state: &DaemonState, path: &Path) {
    let removed = state.with_clones(|clones, _| {
        let key = clones
            .ledger
            .entries
            .iter()
            .find(|(_, e)| e.dest == path)
            .map(|(k, _)| k.clone())?;
        clones.ledger.entries.remove(&key);
        clones.persist();
        if let Some(job) = clones.jobs.get(&key) {
            job.cancel();
            // The job deletes the files when it ends.
            return None;
        }
        Some(key)
    });
    if let Some(key) = removed {
        if let (Ok(repo), Some(root)) = (
            parse_github_url(&format!("https://github.com/{key}")),
            path.parent().and_then(Path::parent),
        ) {
            remove_files(root, &repo, path);
        }
    }
}

/// Whether the project at `path` has a clone that is not ready (FR-006).
pub fn not_ready(state: &DaemonState, path: &Path) -> bool {
    state.with_clones(|clones, _| clones.state_of(path).is_some())
}

#[cfg(test)]
mod tests {
    use super::*;
    use micold_core::trackers::github_url::parse_github_url;

    fn repo() -> RepoIdentity {
        parse_github_url("https://github.com/o/r").unwrap()
    }

    #[test]
    fn the_forge_base_follows_the_environment_knob() {
        assert_eq!(forge_base_from(None), "https://github.com");
        assert_eq!(forge_base_from(Some("  ")), "https://github.com");
        assert_eq!(
            forge_base_from(Some("http://fake-github:8080/")),
            "http://fake-github:8080"
        );
    }

    #[test]
    fn git_failures_reach_clients_as_classes_only() {
        let cases = [
            ("remote: Repository not found.\nfatal: repository 'https://github.com/o/r.git/' not found", CloneReasonWire::NotFoundOrNoAccess),
            ("fatal: could not read Username for 'https://github.com': terminal prompts disabled", CloneReasonWire::NotFoundOrNoAccess),
            ("fatal: unable to access 'https://github.com/o/r.git/': Could not resolve host: github.com", CloneReasonWire::Unreachable),
            ("fatal: write error: No space left on device", CloneReasonWire::DiskFull),
            ("fatal: something odd", CloneReasonWire::Other),
        ];
        for (stderr, reason) in cases {
            assert_eq!(
                reason_of(&CloneFailureWire::classify(stderr)),
                reason,
                "{stderr}"
            );
        }
    }

    #[test]
    fn the_log_line_carries_no_credential() {
        let text = "fatal: unable to access 'https://x-access-token:ghp_abc123@github.com/o/r.git/': 403\ntoken gho_zzz here https://github.com/o/r";
        let out = scrub(text);
        assert!(
            !out.contains("ghp_abc123") && !out.contains("gho_zzz"),
            "{out}"
        );
        assert!(!out.contains("x-access-token"), "{out}");
        assert!(out.contains("https://github.com/o/r"), "{out}");
        assert_eq!(scrub("fatal: no such thing"), "fatal: no such thing");
        assert_eq!(
            scrub("see https://user:pw@example.com/x now"),
            "see https://[redacted]@example.com/x now"
        );
    }

    #[test]
    fn the_ledger_round_trips_through_an_atomic_write() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(LEDGER_FILE);
        assert_eq!(Ledger::load(&file), Ledger::default());
        let mut ledger = Ledger::default();
        ledger.start(&repo(), dir.path().join("o/r"));
        ledger.save(&file).unwrap();
        assert_eq!(Ledger::load(&file), ledger);
        let names: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names, vec![std::ffi::OsString::from(LEDGER_FILE)]);
        let json: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(json["version"], 1);
        assert!(json["entries"]["o/r"]["dest"].is_string());
    }

    #[test]
    fn recovery_marks_a_running_clone_interrupted_and_drops_orphans() {
        let mut ledger = Ledger::default();
        ledger.start(&repo(), PathBuf::from("/c/o/r"));
        let gone = parse_github_url("https://github.com/o/gone").unwrap();
        ledger.start(&gone, PathBuf::from("/c/o/gone"));
        ledger.recover(|p| p == Path::new("/c/o/r"));
        assert_eq!(ledger.entries.len(), 1);
        assert_eq!(
            ledger.state_of(Path::new("/c/o/r")),
            Some(&CloneStateWire::Failed {
                repo: "o/r".into(),
                reason: CloneReasonWire::Interrupted
            })
        );
    }

    #[test]
    fn the_sweep_removes_partials_only() {
        let root = tempfile::tempdir().unwrap();
        for d in [
            "o/r",
            "o/.partial-r-1-a",
            "o/.partial-x-1-b",
            "p/.partial-q-2-c",
        ] {
            std::fs::create_dir_all(root.path().join(d)).unwrap();
        }
        assert_eq!(sweep_partials(root.path(), Some(&repo())), 1);
        assert!(root.path().join("o/.partial-x-1-b").exists());
        assert_eq!(sweep_partials(root.path(), None), 2);
        assert!(root.path().join("o/r").exists());
        assert_eq!(dest_of(root.path(), &repo()), root.path().join("o/r"));
    }

    #[test]
    fn a_re_add_while_a_forgotten_clone_stops_is_refused_busy() {
        let root = tempfile::tempdir().unwrap();
        let state = DaemonState::new(crate::platform::catalog::Catalog::ephemeral());
        state.recover_clones(None, Some(root.path()));
        state.with_clones(|clones, _| {
            clones.jobs.insert("o/r".into(), CancelToken::new());
        });
        let refused = register(&state, "https://github.com/o/r");
        assert!(matches!(refused, Err(Refusal::Busy)));
    }
}
