//! Projects added by GitHub URL (#2081): the clone ledger (`clones.json`), the failure classes
//! clients see, and the startup recovery. A project whose clone is not ready has an entry here;
//! a ready one has none (data-model.md *Clone ledger*).

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

use micold_core::github_url::RepoIdentity;
use micold_core::protocol::messages::{CloneFailureWire, CloneReasonWire, CloneStateWire};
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
        micold_core::store::write_atomic(file, &json)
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

#[cfg(test)]
mod tests {
    use super::*;
    use micold_core::github_url::parse_github_url;

    fn repo() -> RepoIdentity {
        parse_github_url("https://github.com/o/r").unwrap()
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
}
