//! The worktrees the daemon knows per project, and the gate that serializes work on them.
//!
//! Git is the single source of truth for worktrees (FR-018); this is what the last discovery
//! found, so a catalog snapshot surfaces them without running git. The part has its own lock,
//! a leaf: nothing is called while it is held, and git runs outside it.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use micold_core::workspaces::worktree::Worktree;

use crate::platform::ranked_lock::{ranks, RankedMutex};

#[derive(Default)]
struct Known {
    /// Absent for a project not yet discovered.
    found: HashMap<PathBuf, Vec<Worktree>>,
    /// One mutual-exclusion gate per project for mutating worktree work (BUG-009, T120). Creates
    /// run as spawned tasks (FR-026a), so their serialization is stated here. Keyed by project
    /// because two projects share no git state to race over.
    gates: HashMap<PathBuf, Arc<tokio::sync::Mutex<()>>>,
}

/// See the module documentation.
pub struct Worktrees {
    known: RankedMutex<Known>,
}

impl Default for Worktrees {
    fn default() -> Self {
        Self {
            known: RankedMutex::new(ranks::WORKTREES, Known::default()),
        }
    }
}

impl Worktrees {
    /// `project`'s worktrees as last discovered; `None` before the first discovery.
    pub fn of(&self, project: &Path) -> Option<Vec<Worktree>> {
        self.known.lock().found.get(project).cloned()
    }

    /// `project`'s worktree at `dir_name`.
    pub fn find(&self, project: &Path, dir_name: &str) -> Option<Worktree> {
        let known = self.known.lock();
        let found = known.found.get(project)?;
        found.iter().find(|w| w.dir_name == dir_name).cloned()
    }

    pub fn discovered(&self, project: &Path) -> bool {
        self.known.lock().found.contains_key(project)
    }

    /// Replace what is known of `project` with a discovery's result.
    pub fn set(&self, project: &Path, found: Vec<Worktree>) {
        self.known.lock().found.insert(project.to_path_buf(), found);
    }

    /// Forget what is known of `project`: it is gone, or not a repository.
    pub fn forget(&self, project: &Path) {
        self.known.lock().found.remove(project);
    }

    /// The gate serializing mutating worktree work on `project`, made on first use. Take it inside
    /// the spawned operation, never on the connection loop (FR-026a).
    pub fn gate(&self, project: &Path) -> Arc<tokio::sync::Mutex<()>> {
        let mut known = self.known.lock();
        Arc::clone(known.gates.entry(project.to_path_buf()).or_default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_project_is_unknown_until_discovered_and_after_it_is_forgotten() {
        let worktrees = Worktrees::default();
        let project = Path::new("/p");
        assert!(!worktrees.discovered(project));
        worktrees.set(project, Vec::new());
        assert_eq!(worktrees.of(project), Some(Vec::new()));
        assert_eq!(worktrees.find(project, "a"), None);
        worktrees.forget(project);
        assert_eq!(worktrees.of(project), None);
    }

    #[test]
    fn work_on_one_project_does_not_wait_for_another() {
        let worktrees = Worktrees::default();
        let busy = worktrees.gate(Path::new("/a"));
        let _held = busy.try_lock().unwrap();
        assert!(worktrees.gate(Path::new("/a")).try_lock().is_err());
        assert!(worktrees.gate(Path::new("/b")).try_lock().is_ok());
    }
}
