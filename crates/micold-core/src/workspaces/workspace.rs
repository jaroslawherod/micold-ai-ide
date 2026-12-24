//! The known-projects catalog and the single active-working-space pointer.
//!
//! Pure in-memory model with no I/O. Mutating operations (open/activate, availability
//! refresh, rename) are added per user story. Persistence goes through the
//! [`crate::workspaces::store::ProjectStore`] boundary.
//!
//! Invariant: `active`, when `Some`, always references a `path` present in `projects`,
//! and no two projects share a canonical `path` (FR-012, FR-013).

use crate::sessions::session::{Session, SessionId};
use crate::workspaces::fs_scan::FolderScanner;
use crate::workspaces::project::{
    canonicalize_best_effort, validate_rename, Availability, Project, RenameError,
};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// The known-projects list plus the single active working space (referenced by path).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Workspace {
    /// Known projects; at most one entry per canonical `path` (FR-012).
    pub projects: Vec<Project>,
    /// The active working space, by path. `None` before any project is opened (FR-016);
    /// at most one at a time (FR-013).
    pub active: Option<PathBuf>,
    /// Persisted sessions per project path (feature 005, FR-020). Keyed by the project's
    /// canonical path; restored `Idle` and resumed on reopen (FR-023a).
    pub sessions: BTreeMap<PathBuf, Vec<Session>>,
    /// Per-worktree display-name overrides (feature 008, FR-014/FR-015). Keyed by project
    /// path, then by worktree `dir_name`. Purely a display label — never the folder or branch
    /// on disk. Persisted; absent for worktrees never renamed.
    pub worktree_names: BTreeMap<PathBuf, BTreeMap<String, String>>,
    /// Worktrees the user asked this app to show that live outside the directory it creates its own
    /// in (016 BUG-002, FR-027/FR-030). Keyed by project path, exactly as [`Self::sessions`] is.
    ///
    /// Absolute paths, and the only thing recorded: everything *about* an included worktree — its
    /// branch, its health, whether it is still there at all — is derived from git and the filesystem
    /// at read time, like every other worktree. What cannot be derived is the wish, because git
    /// reports the same records whether or not the user wants one of them shown (research R13).
    ///
    /// Written by the **daemon**, for the reason [`Self::foreground_by_project`] gives.
    pub included_worktrees: BTreeMap<PathBuf, Vec<PathBuf>>,
    /// The session each project was last showing (feature 025, FR-001). Keyed by the project's
    /// canonical path, exactly as [`Self::sessions`] is, so the two are found by the same key.
    ///
    /// Persisted, which is the point: this used to live on the client and die at exit, so every
    /// launch started on the project overview. It is a **hint, not a promise** — it may name a
    /// session that has since been closed or removed, and nothing validates it here. Whether it
    /// can be honoured is decided when it is used, by the one function that already answers that
    /// (`explain_foreground`).
    ///
    /// The **daemon** owns writing it, like everything else in this store: the client reads it and
    /// keeps it current in memory, but `store.rs` has no locking, so a client-side save would
    /// clobber whatever the daemon had written since the client loaded.
    pub foreground_by_project: BTreeMap<PathBuf, SessionId>,
    /// Projects whose durable state could not be read **this run** (feature 029, FR-011).
    ///
    /// Never persisted, and deliberately not an `Option` around the record set: the failure is a
    /// property of this process's reading of the disk, not of the project, and a later run that
    /// reads the file must not inherit it.
    ///
    /// It exists so a save never overwrites a file this run could not read (store.rs).
    pub unreadable_projects: BTreeSet<PathBuf>,
    /// Each project's terminal-area pane layout (feature 484, FR-013), keyed by project path like
    /// [`Self::sessions`]. A project without an entry has the single default pane.
    ///
    /// Written by the **daemon** (`SetPaneLayout`), for the reason [`Self::foreground_by_project`]
    /// gives. Terminals a layout names are not checked against [`Self::sessions`] here: one that
    /// no longer exists is kept and shown as an empty pane (FR-014).
    pub pane_layouts: BTreeMap<PathBuf, crate::sessions::pane_layout::PaneLayout>,
    /// Which daemon each worktree runs on (feature 491, FR-003, FR-006). Keyed by project path,
    /// then by worktree `dir_name`, with the reserved key `""` for the Default location.
    ///
    /// Persisted in the project's own state file and resolved through
    /// [`crate::fleet::daemons::Binding::resolve`]: an absent key is not "no daemon" but the legacy
    /// default's, and a key naming an unknown id reads as no daemon without being rewritten.
    pub bindings: BTreeMap<PathBuf, BTreeMap<String, crate::fleet::daemons::DaemonId>>,
    /// The issue source the add-worktree dialog last used in each project (feature 533, FR-016),
    /// keyed by project path. A project without an entry opens on GitHub.
    ///
    /// Written by the **client** through [`crate::workspaces::store::ProjectStore::save_issue_source`], like
    /// [`Self::bindings`].
    pub issue_sources: BTreeMap<PathBuf, crate::trackers::jira::IssueProvider>,
    /// The stable id of each worktree (spec 1857, FR-014): project path, then worktree `dir_name`.
    /// Written by the **daemon**; absent for a project that predates the feature until its first
    /// worktree refresh.
    pub worktree_ids: BTreeMap<PathBuf, BTreeMap<String, crate::workspaces::worktree::WorktreeId>>,
    /// The parent link of each child worktree (spec 1857), keyed by project path, then by the
    /// child's id. A worktree with no entry has no parent.
    pub worktree_parents: BTreeMap<
        PathBuf,
        BTreeMap<crate::workspaces::worktree::WorktreeId, crate::workspaces::worktree::ParentLink>,
    >,
    /// The stored role and depth of each worktree created with no parent link (spec 2414 D3),
    /// keyed by project path, then by the worktree's id. A linked worktree keeps them on its link.
    pub worktree_roles: BTreeMap<
        PathBuf,
        BTreeMap<crate::workspaces::worktree::WorktreeId, crate::workspaces::depth::Standing>,
    >,
}

impl Workspace {
    /// An empty catalog with no active project (the first-run state).
    pub fn empty() -> Self {
        Self::default()
    }

    /// Borrow the currently active project, if any (FR-015).
    pub fn active_project(&self) -> Option<&Project> {
        let active = self.active.as_ref()?;
        self.projects.iter().find(|p| &p.path == active)
    }

    /// Open a chosen folder as a project and make it the active working space.
    ///
    /// The path is canonicalized for a stable identity. If a project with that path is
    /// already known, its existing entry is activated (no duplicate, FR-012); otherwise a
    /// new project is created with the default display name (FR-004) and the git status +
    /// availability observed via `scanner` (FR-007). Either way it becomes the single
    /// active working space, replacing any previous one (FR-005, FR-013).
    pub fn open_or_activate(&mut self, path: PathBuf, scanner: &dyn FolderScanner) {
        let path = canonicalize_best_effort(&path);
        if !self.projects.iter().any(|p| p.path == path) {
            // A remote project's folder is the host's to judge, never this machine's scanner's
            // (feature 489): it was verified over the wire before it got here.
            let remote = crate::fleet::ssh::RemoteLocation::parse(&path).is_some();
            let availability = if remote || scanner.is_available(&path) {
                Availability::Available
            } else {
                Availability::Unavailable
            };
            let is_git = remote || scanner.is_git_repo(&path);
            let project = Project::new(path.clone(), is_git, availability);
            self.projects.push(project);
        }
        self.active = Some(path);
    }

    /// Rename a known project's display name (FR-017). The new name is validated (FR-020);
    /// on success only the stored `display_name` changes — the folder on disk is never
    /// touched (FR-018). Names need not be unique (FR-021). A rejected rename leaves the
    /// previous name unchanged. Returns `Ok(())` on success, or the [`RenameError`] /
    /// `Ok(())` no-op if the path is unknown.
    pub fn rename(&mut self, path: &Path, new_name: &str) -> Result<(), RenameError> {
        let name = validate_rename(new_name)?;
        // Normalize the lookup path the same way projects are stored, so the match is consistent
        // with `open_or_activate`/`activate` (now a deterministic, filesystem-independent
        // normalization — see `canonicalize_best_effort`).
        let path = canonicalize_best_effort(path);
        if let Some(project) = self.projects.iter_mut().find(|p| p.path == path) {
            project.display_name = name;
        }
        Ok(())
    }

    /// Forget a known project: remove its record and every piece of application-stored metadata
    /// keyed by its path (feature 014, FR-003/FR-005). The path is canonicalized the same way
    /// `open_or_activate`/`activate`/`rename` do, so any equivalent spelling matches.
    ///
    /// Removes the `projects` entry, its `sessions[path]`, its `worktree_names[path]`, and its
    /// `foreground_by_project[path]`. If the
    /// forgotten project was the active working space, the active pointer is cleared so the
    /// documented invariant (`active`, when `Some`, references a present `path`) still holds
    /// (FR-008). A no-op when the path is unknown. Non-destructive: this touches only in-memory
    /// state — the folder, its files, and any git worktrees on disk are never modified (FR-006);
    /// deleting the project's *persisted* per-project state file is the store/binary's job.
    pub fn forget(&mut self, path: &Path) {
        let path = canonicalize_best_effort(path);
        self.projects.retain(|p| p.path != path);
        self.sessions.remove(&path);
        self.worktree_names.remove(&path);
        self.included_worktrees.remove(&path);
        // Feature 025: the memory is keyed by project path like everything above, so it goes with
        // the project. Leaving it would restore a session from a life the user deliberately ended,
        // and would name a session whose record has just gone with it.
        self.foreground_by_project.remove(&path);
        self.unreadable_projects.remove(&path);
        // Feature 484 (FR-013): the panes go with the project.
        self.pane_layouts.remove(&path);
        self.issue_sources.remove(&path);
        // Feature 491: so do its daemon bindings.
        self.bindings.remove(&path);
        self.worktree_ids.remove(&path);
        self.worktree_parents.remove(&path);
        self.worktree_roles.remove(&path);
        if self.active.as_ref() == Some(&path) {
            self.active = None;
        }
    }

    /// Every session id recorded for `project_path` (canonicalized), across all its locations
    /// (worktrees and the Default root). Empty when the project is unknown or has no sessions.
    /// Pure read used by the binary to stop a forgotten project's live processes (feature 014,
    /// FR-010); parallels [`Self::running_session_count`].
    pub fn session_ids_of_project(&self, project_path: &Path) -> Vec<SessionId> {
        let key = canonicalize_best_effort(project_path);
        self.sessions
            .get(&key)
            .map(|list| list.iter().map(|s| s.id).collect())
            .unwrap_or_default()
    }

    /// The custom display name for a worktree of the active project, if one was set (feature
    /// 008, FR-014). `None` ⇒ the caller derives the name from the directory name.
    pub fn worktree_name(&self, dir_name: &str) -> Option<&str> {
        let path = self.active.as_ref()?;
        self.worktree_names
            .get(path)?
            .get(dir_name)
            .map(String::as_str)
    }

    /// Set (or overwrite) a worktree's custom display name for the active project (feature 008,
    /// FR-014). The name is validated + trimmed (FR-020); on success ONLY the stored label
    /// changes — never the folder or git branch (FR-007). No active project ⇒ no-op.
    pub fn set_worktree_name(&mut self, dir_name: &str, new_name: &str) -> Result<(), RenameError> {
        let name = validate_rename(new_name)?;
        if let Some(path) = self.active.clone() {
            self.worktree_names
                .entry(path)
                .or_default()
                .insert(dir_name.to_string(), name);
        }
        Ok(())
    }

    /// Remove a worktree's display-name override for the active project (feature 008), reverting
    /// it to the derived name. No error if absent — used to clean up on delete.
    pub fn clear_worktree_name(&mut self, dir_name: &str) {
        if let Some(path) = self.active.as_ref() {
            if let Some(map) = self.worktree_names.get_mut(path) {
                map.remove(dir_name);
                if map.is_empty() {
                    let path = path.clone();
                    self.worktree_names.remove(&path);
                }
            }
        }
    }

    /// Bind a location of `project` to `daemon` in memory (feature 491, FR-006). `key` is a
    /// worktree's `dir_name`, or `""` for the Default location. Persisting it is the store's
    /// [`crate::workspaces::store::ProjectStore::save_binding`].
    pub fn bind(&mut self, project: &Path, key: &str, daemon: crate::fleet::daemons::DaemonId) {
        self.bindings
            .entry(project.to_path_buf())
            .or_default()
            .insert(key.to_string(), daemon);
    }

    /// Drop the binding of `key` in `project` in memory (a worktree was deleted), pruning an
    /// emptied project key. Persisting it is [`crate::workspaces::store::ProjectStore::remove_binding`].
    /// Idempotent.
    pub fn unbind(&mut self, project: &Path, key: &str) {
        if let Some(keys) = self.bindings.get_mut(project) {
            keys.remove(key);
            if keys.is_empty() {
                self.bindings.remove(project);
            }
        }
    }

    /// Recompute every project's availability from the filesystem (FR-022). Called after
    /// loading the catalog and whenever the list is (re)presented, so folders removed while
    /// Re-read one project's folder facts (availability and whether it is a git repository), as a
    /// project added before its folder existed needs once the folder arrives (#2081). Whether
    /// anything changed.
    pub fn rescan(&mut self, path: &Path, scanner: &dyn FolderScanner) -> bool {
        let Some(project) = self.projects.iter_mut().find(|p| p.path == path) else {
            return false;
        };
        let availability = if scanner.is_available(path) {
            Availability::Available
        } else {
            Availability::Unavailable
        };
        let is_git = scanner.is_git_repo(path);
        let changed = project.availability != availability || project.is_git_repo != is_git;
        project.availability = availability;
        project.is_git_repo = is_git;
        changed
    }

    /// the app was closed are correctly shown as unavailable.
    pub fn refresh_availability(&mut self, scanner: &dyn FolderScanner) {
        for project in &mut self.projects {
            if crate::fleet::ssh::RemoteLocation::parse(&project.path).is_some() {
                continue;
            }
            project.availability = if scanner.is_available(&project.path) {
                Availability::Available
            } else {
                Availability::Unavailable
            };
        }
    }

    /// Find a session by id across **all** projects (feature 008, FR-011). Returns the
    /// owning project's path together with the session, or `None` if no project holds it.
    /// Total lookup — used by project-aware crash handling, which must resolve a session
    /// even when its project is not the active one.
    pub fn find_session(&self, id: SessionId) -> Option<(&Path, &Session)> {
        self.sessions.iter().find_map(|(path, list)| {
            list.iter()
                .find(|s| s.id == id)
                .map(|s| (path.as_path(), s))
        })
    }

    /// Mutable variant of [`find_session`](Self::find_session): resolve a session by id
    /// across all projects and borrow it mutably, returning its owning project path
    /// (cloned, so the caller can use it after the borrow ends).
    pub fn find_session_mut(&mut self, id: SessionId) -> Option<(PathBuf, &mut Session)> {
        for (path, list) in self.sessions.iter_mut() {
            if let Some(session) = list.iter_mut().find(|s| s.id == id) {
                return Some((path.clone(), session));
            }
        }
        None
    }

    /// The number of currently active (running/starting/restarting) sessions for a project
    /// (feature 008, FR-007). `0` for a project with none, or an unknown path. Pure — this is
    /// the source for the switcher's running-background indicator (research R6).
    pub fn running_session_count(&self, path: &Path) -> usize {
        let key = canonicalize_best_effort(path);
        self.sessions
            .get(&key)
            .map(|list| list.iter().filter(|s| s.is_active()).count())
            .unwrap_or(0)
    }

    /// The number of unread sessions a project holds (feature 039, FR-021, FR-022), less the
    /// session `in_view` and any closed one (feature 575, FR-010). `0` for a project with none,
    /// or an unknown path.
    ///
    /// Counted from [`Self::sessions`], which holds every session of the project: those of the
    /// Default entry and those of worktrees the sidebar's filter hides. `in_view` is the session
    /// the asking window has in view, which is read there before the service says so (FR-019).
    /// Parallels [`Self::running_session_count`].
    pub fn unread_session_count(&self, path: &Path, in_view: Option<SessionId>) -> usize {
        let key = canonicalize_best_effort(path);
        self.sessions
            .get(&key)
            .map(|list| {
                list.iter()
                    .filter(|s| crate::sessions::attention::counts_as_unread(s, in_view))
                    .count()
            })
            .unwrap_or(0)
    }

    /// The number of unread sessions in every known project except `active` (feature 039,
    /// FR-023): what the switcher's button shows. With no active project every project counts.
    ///
    /// No session in view is left out: a session in view is always of the active project.
    pub fn other_projects_unread(&self, active: Option<&Path>) -> usize {
        let active = active.map(canonicalize_best_effort);
        self.projects
            .iter()
            .filter(|p| Some(&p.path) != active.as_ref())
            .map(|p| self.unread_session_count(&p.path, None))
            .sum()
    }

    /// Clear the active project if its folder is unavailable, returning its path (FR-023, 002
    /// BUG-004).
    ///
    /// For the restore at launch, where `active` comes from the persisted `last_active` rather than
    /// from [`Self::activate`]'s guard. Deliberately not folded into
    /// [`Self::refresh_availability`]: that also runs while the application is in use, and a
    /// folder vanishing under the project being worked in is not a reason to drop the working
    /// space out from under its sessions.
    pub fn release_unavailable_active(&mut self) -> Option<PathBuf> {
        let active = self.active.as_ref()?;
        let unavailable = self
            .projects
            .iter()
            .any(|p| &p.path == active && p.availability == Availability::Unavailable);
        if unavailable {
            self.active.take()
        } else {
            None
        }
    }

    /// The path a folder the user chose should be known by (FR-012, 002 BUG-002).
    ///
    /// `resolve` is the filesystem's answer to "where is this, really" — in the binary
    /// [`crate::workspaces::fs_scan::resolve_path`], which follows symlinks. The chosen folder is identified by
    /// that resolved path, because that is how git records the repository and every worktree in
    /// it. A project already in the catalog under another spelling of the same folder — one opened
    /// through a symlink before identity was resolved — keeps its stored path, so opening the
    /// folder again activates that entry rather than adding a second one.
    pub fn identity_for(&self, chosen: &Path, resolve: &dyn Fn(&Path) -> PathBuf) -> PathBuf {
        let resolved = resolve(chosen);
        self.projects
            .iter()
            .find(|p| p.path == resolved || resolve(&p.path) == resolved)
            .map(|p| p.path.clone())
            .unwrap_or(resolved)
    }

    /// Activate a known project by path, replacing any previous active project.
    ///
    /// Rejected (returns `false`, leaving the current active unchanged) if the path is
    /// unknown or the project is `Unavailable` (FR-013, FR-023). Used to reopen a project
    /// from the known-projects list.
    pub fn activate(&mut self, path: &Path) -> bool {
        let path = canonicalize_best_effort(path);
        match self.projects.iter().find(|p| p.path == path) {
            Some(p) if p.availability == Availability::Available => {
                self.active = Some(path);
                true
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sessions::session::{AiCli, SessionLocation};

    const P: &str = "/p";
    const Q: &str = "/q";
    const R: &str = "/r";

    fn session(location: SessionLocation, unread: bool) -> Session {
        let mut session = Session::start_new(location, AiCli::ClaudeCode);
        session.unread = unread;
        session
    }

    fn unread_in(worktree: &str) -> Session {
        session(SessionLocation::Worktree(worktree.to_string()), true)
    }

    /// A workspace of the known projects `projects`, each with its sessions, and none active.
    fn workspace_of(projects: Vec<(&str, Vec<Session>)>) -> Workspace {
        let mut workspace = Workspace::empty();
        for (path, sessions) in projects {
            workspace.projects.push(Project {
                path: PathBuf::from(path),
                display_name: path.trim_start_matches('/').to_string(),
                is_git_repo: true,
                availability: Availability::Available,
                area: None,
            });
            workspace.sessions.insert(PathBuf::from(path), sessions);
        }
        workspace
    }

    /// U36 (FR-022, US2 scenario 14): the count is of the project's sessions, not of the rows the
    /// sidebar draws, so a worktree its tag filter hides is counted like any other.
    #[test]
    fn the_unread_count_covers_the_default_entry_and_every_worktree() {
        let workspace = workspace_of(vec![(
            P,
            vec![
                session(SessionLocation::Default, true),
                unread_in("shown"),
                unread_in("hidden-by-the-filter"),
                session(SessionLocation::Worktree("shown".to_string()), false),
            ],
        )]);

        assert_eq!(
            workspace.unread_session_count(Path::new(P), None),
            3,
            "one unread session of the Default entry and one of each of two worktrees"
        );
    }

    /// U37 (FR-019): the session the window has in view is read at once.
    #[test]
    fn the_unread_count_leaves_out_the_session_in_view() {
        let workspace = workspace_of(vec![(P, vec![unread_in("a"), unread_in("b")])]);
        let in_view = workspace.sessions[Path::new(P)][0].id;

        assert_eq!(
            workspace.unread_session_count(Path::new(P), Some(in_view)),
            1,
            "of two unread sessions, the one in view is not counted"
        );
        assert_eq!(
            workspace.unread_session_count(Path::new(P), Some(SessionId::new())),
            2,
            "a session in view that is not of this project takes nothing from its count"
        );
    }

    /// U38 (FR-021).
    #[test]
    fn the_unread_count_is_zero_for_a_project_with_no_unread_session() {
        let workspace = workspace_of(vec![
            (P, vec![session(SessionLocation::Default, false)]),
            (Q, Vec::new()),
        ]);

        assert_eq!(workspace.unread_session_count(Path::new(P), None), 0);
        assert_eq!(workspace.unread_session_count(Path::new(Q), None), 0);
        assert_eq!(
            workspace.unread_session_count(Path::new("/unknown"), None),
            0,
            "a path that is no known project has no unread session"
        );
    }

    /// U39 (FR-023, US2 scenario 15).
    #[test]
    fn the_other_projects_total_sums_every_project_but_the_active_one() {
        let workspace = workspace_of(vec![
            (P, Vec::new()),
            (Q, vec![unread_in("a"), unread_in("b")]),
            (R, vec![unread_in("c")]),
        ]);

        assert_eq!(
            workspace.other_projects_unread(Some(Path::new(P))),
            3,
            "two unread sessions in Q and one in R, with P active"
        );
        assert_eq!(
            workspace.other_projects_unread(None),
            3,
            "with no project active every project is another one"
        );
    }

    /// U40 (FR-023, US2 scenario 16).
    #[test]
    fn the_other_projects_total_leaves_out_the_active_project() {
        let workspace = workspace_of(vec![(P, vec![unread_in("a")]), (Q, Vec::new())]);

        assert_eq!(
            workspace.other_projects_unread(Some(Path::new(P))),
            0,
            "the only unread session is in the active project"
        );
    }

    /// U41 (FR-023, US2 scenario 17): whether or not Q's sessions were read.
    #[test]
    fn after_a_switch_the_other_projects_total_counts_the_remaining_projects_only() {
        let workspace = workspace_of(vec![
            (P, Vec::new()),
            (Q, vec![unread_in("a"), unread_in("b")]),
            (R, vec![unread_in("c")]),
        ]);

        assert_eq!(
            workspace.other_projects_unread(Some(Path::new(Q))),
            1,
            "with Q active its two unread sessions leave the total, and R's one stays"
        );
    }

    fn closed_unread_in(worktree: &str) -> Session {
        let mut closed = unread_in(worktree);
        closed.archived = true;
        closed
    }

    /// Feature 575 A8 (FR-010, 039 US1 scenario 9): a closed session is not counted.
    #[test]
    fn the_unread_count_leaves_out_a_closed_session() {
        let workspace = workspace_of(vec![(P, vec![unread_in("a"), closed_unread_in("a")])]);

        assert_eq!(
            workspace.unread_session_count(Path::new(P), None),
            1,
            "the closed unread session adds nothing"
        );
    }

    /// Feature 575 A8 (FR-010): the button's total leaves out closed sessions too.
    #[test]
    fn the_other_projects_total_leaves_out_closed_sessions() {
        let workspace = workspace_of(vec![
            (P, Vec::new()),
            (Q, vec![unread_in("a"), closed_unread_in("b")]),
            (R, vec![closed_unread_in("c")]),
        ]);

        assert_eq!(
            workspace.other_projects_unread(Some(Path::new(P))),
            1,
            "the button's total counts Q's open unread session and neither closed one (A8)"
        );
    }
}
