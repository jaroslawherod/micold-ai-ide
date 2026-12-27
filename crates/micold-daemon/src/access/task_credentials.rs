//! The credentials of the work orders in hand: the held tokens, what each task gave the sessions of
//! its directory, the `location` orders still waiting for their session, and the git author
//! remembered per project (#2126, #2248, BUG-2222).
//!
//! The part has its own lock, ranked before the daemon's core lock: an operation here may be
//! asked for what the catalog holds (which directories have a session), never the other way round.

use std::collections::{HashMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};
use std::time::Instant;

use micold_core::access::upstream_credentials::UpstreamGrant;
use micold_core::coordination::work_order::{HandedToken, TaskId, WorkspaceAccess};
use micold_core::workspaces::project_registry::GitIdentity;

use crate::access::secrets::Secrets;
use crate::access::task_tokens::{TaskEnv, TaskTokens};
use crate::platform::ranked_lock::{ranks, RankedMutex};

/// The waiting client's number, as the connection registry gives it.
type ClientId = u64;

/// The environment a task gives its sessions and the `-c` pairs of its worktree create.
pub type SessionEnv = (Vec<(String, String)>, Vec<String>);

/// The order that asks for a task to be held.
pub struct TaskOrder<'a> {
    pub task: &'a TaskId,
    pub project: &'a str,
    pub token: Option<&'a HandedToken>,
    pub env_allowlist: &'a [String],
    pub upstreams: &'a [UpstreamGrant],
}

#[derive(Default)]
struct Held {
    /// By working directory: the task of the sessions that start there.
    sessions: HashMap<PathBuf, (TaskId, SessionEnv)>,
    /// The allowlist names of the order that started the task of a directory (#2175): names only.
    allowlist: HashMap<PathBuf, (TaskId, Vec<String>)>,
    /// BUG-2222: the location tasks a directory's sessions got from an agent's location rather than
    /// from an order of their own. One stays listed after the location's own order takes the
    /// directory over, as the sessions already there keep its socket.
    shared: HashMap<PathBuf, Vec<TaskId>>,
    /// The location each shared task came from (BUG-2626), by where it is used; read only while
    /// the directory is in `shared`.
    origins: HashMap<PathBuf, PathBuf>,
    /// The `location` orders waiting for their `SessionCreate` (#2126 M6): the client that sent
    /// each and until when it waits.
    waits: HashMap<PathBuf, Vec<(ClientId, Instant)>>,
    /// The git author the last order for each project root carried (#2248).
    identities: HashMap<PathBuf, GitIdentity>,
}

/// The ssh rewrites and the environment variables of a task.
pub type CreateExtras = (Vec<String>, Vec<(String, String)>);

/// See the module documentation.
pub struct TaskCredentials {
    /// Its own lock inside: a git helper's answer waits on nothing here.
    tokens: TaskTokens,
    held: RankedMutex<Held>,
}

impl TaskCredentials {
    pub fn new(tokens: TaskTokens) -> Self {
        Self {
            tokens,
            held: RankedMutex::new(ranks::TASK_CREDENTIALS, Held::default()),
        }
    }

    pub fn tokens(&self) -> &TaskTokens {
        &self.tokens
    }

    /// The environment of the task held for `cwd`.
    pub fn env_at(&self, cwd: &Path) -> Option<Vec<(String, String)>> {
        let held = self.held.lock();
        held.sessions.get(cwd).map(|(_, (env, _))| env.clone())
    }

    /// The ssh rewrites and the environment a create in `cwd` runs with, while a task is held.
    pub fn create_extras(&self, cwd: &Path) -> Option<CreateExtras> {
        let held = self.held.lock();
        held.sessions
            .get(cwd)
            .map(|(_, (env, rewrites))| (rewrites.clone(), env.clone()))
    }

    pub fn has_task_in(&self, cwd: &Path) -> bool {
        self.held.lock().sessions.contains_key(cwd)
    }

    pub fn task_at(&self, cwd: &Path) -> Option<TaskId> {
        let held = self.held.lock();
        held.sessions.get(cwd).map(|(task, _)| task.clone())
    }

    /// The allowlist names of the task started in `cwd`.
    pub fn allowlist_of(&self, cwd: &Path) -> Vec<String> {
        let held = self.held.lock();
        held.allowlist
            .get(cwd)
            .map(|(_, names)| names.clone())
            .unwrap_or_default()
    }

    /// Run `f` with the directories that hold a task, which stay as they are until it returns: a
    /// start remembers its token before its session is listed.
    pub fn with_task_dirs<R>(&self, f: impl FnOnce(&dyn Fn(&Path) -> bool) -> R) -> R {
        let held = self.held.lock();
        f(&|cwd| held.sessions.contains_key(cwd))
    }

    /// Remember the author an order carried for `project`; none clears it.
    pub fn remember_identity(&self, project: &Path, identity: Option<&GitIdentity>) {
        let mut held = self.held.lock();
        match identity {
            Some(identity) => {
                held.identities
                    .insert(project.to_path_buf(), identity.clone());
            }
            None => {
                held.identities.remove(project);
            }
        }
    }

    /// The author of the innermost remembered project root above `cwd`.
    pub fn identity_above(&self, cwd: &Path) -> Option<GitIdentity> {
        let held = self.held.lock();
        held.identities
            .iter()
            .filter(|(root, _)| cwd.starts_with(root))
            .max_by_key(|(root, _)| root.components().count())
            .map(|(_, identity)| identity.clone())
    }

    /// Hold `order`'s task for the sessions in `cwd`. A live task there keeps it, except one an
    /// agent's session shares (BUG-2222), which gives way to the location's own order. The same
    /// task again keeps its socket. `session_env` builds what the sessions get from the holding.
    pub fn begin(
        &self,
        order: &TaskOrder<'_>,
        cwd: &Path,
        secrets: &Secrets,
        session_env: impl FnOnce(&TaskEnv) -> SessionEnv,
    ) -> io::Result<()> {
        let TaskOrder {
            task,
            project,
            token,
            env_allowlist,
            upstreams,
        } = *order;
        let mut held = self.held.lock();
        let shared = |live: &TaskId| held.shared.get(cwd).is_some_and(|l| l.contains(live));
        if held
            .sessions
            .get(cwd)
            .is_some_and(|(live, _)| live != task && !(task.is_location() && shared(live)))
        {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                format!("a task is already running in {}", cwd.display()),
            ));
        }
        let tokens = match self.tokens.refresh(task, project, token) {
            Some(tokens) => tokens,
            None => self.tokens.hold(task, project, token)?,
        };
        let lease = std::time::Duration::from_secs(
            token.map_or(micold_core::coordination::work_order::LEASE_SECS, |t| {
                t.lease_secs
            }),
        );
        self.tokens
            .upstreams()
            .hold(task, project, upstreams, lease);
        let env = session_env(&tokens);
        held.sessions.insert(cwd.to_path_buf(), (task.clone(), env));
        if let Some(token) = token {
            secrets.remember(cwd, &token.value);
        }
        held.allowlist
            .insert(cwd.to_path_buf(), (task.clone(), env_allowlist.to_vec()));
        Ok(())
    }

    /// Hold the tokens of a session over several repositories, whose root is `root` (#2816).
    pub fn begin_workspace(
        &self,
        access: &WorkspaceAccess,
        root: &Path,
        github_host: &str,
        secrets: &Secrets,
        session_env: impl FnOnce(&TaskEnv) -> SessionEnv,
    ) -> io::Result<()> {
        let mut held = self.held.lock();
        let tokens = self.tokens.hold_repositories(
            &access.task_id,
            &root.display().to_string(),
            &access.grants,
            github_host,
        )?;
        let env = session_env(&tokens);
        held.sessions
            .insert(root.to_path_buf(), (access.task_id.clone(), env));
        for token in access.grants.iter().filter_map(|g| g.token.as_ref()) {
            secrets.remember(root, &token.value);
        }
        Ok(())
    }

    /// The orchestrator replaced token `name` with `value` for each of `tasks` (#2126, FR-010).
    pub fn update_token(
        &self,
        name: &str,
        value: &micold_core::access::scoped_credential::SecretToken,
        tasks: &[TaskId],
        secrets: &Secrets,
    ) {
        let held = self.held.lock();
        for (cwd, (task, _)) in &held.sessions {
            if tasks.contains(task) {
                secrets.remember(cwd, value);
            }
        }
        drop(held);
        self.tokens.update(name, value, tasks);
    }

    /// `client`'s `SessionCreate` in `cwd` is awaited until `until`.
    pub fn wait(&self, cwd: &Path, client: ClientId, until: Instant) {
        let mut held = self.held.lock();
        held.waits
            .entry(cwd.to_path_buf())
            .or_default()
            .push((client, until));
    }

    /// Drop the waits `gone` picks (by directory, client and deadline). True when one went: the
    /// caller then ends the locations left vacant.
    pub fn drop_waits(&self, mut gone: impl FnMut(&Path, ClientId, Instant) -> bool) -> bool {
        let mut any = false;
        self.held.lock().waits.retain(|cwd, list| {
            list.retain(|(client, until)| {
                let drop = gone(cwd, *client, *until);
                any |= drop;
                !drop
            });
            !list.is_empty()
        });
        any
    }

    /// End every location's task whose directory has no session (`occupied`) and no create on its
    /// way (FR-009). `ended` is told each task that ends.
    ///
    /// One decision under the part's lock (review A round 2 F1), so a `location` order cannot
    /// begin a task between the check and the end. The waits are read before `occupied`: a create
    /// lists its session before it settles its wait, so whichever read comes second sees it.
    pub fn end_vacant(
        &self,
        occupied: impl FnOnce() -> HashSet<PathBuf>,
        mut ended: impl FnMut(&TaskId),
    ) {
        let mut held = self.held.lock();
        // Each place a location's task is used: its entries, and where it is shared (BUG-2222).
        let mut used: Vec<(PathBuf, TaskId)> = held
            .sessions
            .iter()
            .filter(|(_, (task, _))| task.is_location())
            .map(|(cwd, (task, _))| (cwd.clone(), task.clone()))
            .collect();
        used.extend(
            held.shared
                .iter()
                .flat_map(|(cwd, tasks)| tasks.iter().map(move |t| (cwd.clone(), t.clone()))),
        );
        used.sort();
        used.dedup();
        if used.is_empty() {
            return;
        }
        let now = Instant::now();
        held.waits.retain(|_, list| {
            list.retain(|(_, until)| *until > now);
            !list.is_empty()
        });
        let waiting: HashSet<PathBuf> = held.waits.keys().cloned().collect();
        let occupied = occupied();
        let vacant = |cwd: &PathBuf| !occupied.contains(cwd) && !waiting.contains(cwd);
        for (cwd, task) in used.iter().filter(|(cwd, _)| vacant(cwd)) {
            // A task an agent's session shares (BUG-2222) lives while any place it is used is: a
            // vacant one drops only its own use.
            if used.iter().any(|(other, t)| t == task && !vacant(other)) {
                if held.sessions.get(cwd).is_some_and(|(t, _)| t == task) {
                    held.sessions.remove(cwd);
                }
                if held.allowlist.get(cwd).is_some_and(|(t, _)| t == task) {
                    held.allowlist.remove(cwd);
                }
                if let Some(list) = held.shared.get_mut(cwd) {
                    list.retain(|t| t != task);
                }
            } else {
                self.tokens.end(task);
                ended(task);
                forget(&mut held, task);
            }
        }
        held.shared.retain(|_, list| !list.is_empty());
    }

    /// The task is over: drop its holding, its socket and its session environment (FR-009).
    pub fn end(&self, task: &TaskId) {
        self.tokens.end(task);
        forget(&mut self.held.lock(), task);
    }

    /// Share the location task held at `from` into `cwd` (BUG-2222). True when `cwd` holds that
    /// task now.
    pub fn share(&self, from: &Path, cwd: &Path) -> bool {
        let mut held = self.held.lock();
        let Some((task, env)) = held.sessions.get(from).filter(|(t, _)| t.is_location()) else {
            return false;
        };
        let (task, env) = (task.clone(), env.clone());
        match held.sessions.get(cwd) {
            Some((live, _)) if *live != task => return false,
            // Shared by another start already, or the agent's own location.
            Some(_) => {}
            None => {
                if let Some(names) = held.allowlist.get(from).cloned() {
                    held.allowlist.insert(cwd.to_path_buf(), names);
                }
                held.shared
                    .entry(cwd.to_path_buf())
                    .or_default()
                    .push(task.clone());
                held.origins.insert(cwd.to_path_buf(), from.to_path_buf());
                held.sessions.insert(cwd.to_path_buf(), (task, env));
            }
        }
        true
    }

    /// Where the task shared into `cwd` came from, while it is shared there.
    pub fn shared_origin(&self, cwd: &Path) -> Option<PathBuf> {
        let held = self.held.lock();
        let (live, _) = held.sessions.get(cwd)?;
        if !held.shared.get(cwd).is_some_and(|list| list.contains(live)) {
            return None;
        }
        held.origins.get(cwd).cloned()
    }
}

/// Drop everything `held` keeps for `task`.
fn forget(held: &mut Held, task: &TaskId) {
    held.sessions.retain(|_, (id, _)| id != task);
    held.allowlist.retain(|_, (id, _)| id != task);
    held.shared.retain(|_, list| {
        list.retain(|t| t != task);
        !list.is_empty()
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn part(dir: &Path) -> TaskCredentials {
        TaskCredentials::new(TaskTokens::new(dir.join("tokens")))
    }

    fn begin(part: &TaskCredentials, task: &TaskId, cwd: &Path) -> io::Result<()> {
        let order = TaskOrder {
            task,
            project: "github.com/o/r",
            token: None,
            env_allowlist: &["NAME".to_owned()],
            upstreams: &[],
        };
        part.begin(&order, cwd, &Secrets::default(), |_| {
            (vec![("K".to_owned(), "v".to_owned())], Vec::new())
        })
    }

    #[test]
    fn a_held_task_gives_its_directory_its_environment_until_it_ends() {
        let store = tempfile::tempdir().unwrap();
        let part = part(store.path());
        let (task, other) = (TaskId::for_location("p#"), TaskId::for_location("p#other"));
        let cwd = store.path().join("loc");
        begin(&part, &task, &cwd).unwrap();
        assert_eq!(part.task_at(&cwd), Some(task.clone()));
        assert_eq!(part.env_at(&cwd).unwrap()[0].0, "K");
        assert_eq!(part.allowlist_of(&cwd), ["NAME"]);
        assert_eq!(
            begin(&part, &other, &cwd).map_err(|e| e.kind()),
            Err(io::ErrorKind::AlreadyExists)
        );
        part.end(&task);
        assert_eq!(part.task_at(&cwd), None);
        assert!(part.allowlist_of(&cwd).is_empty());
        assert!(!part.tokens().holds(&task));
    }

    #[test]
    fn a_location_task_ends_only_when_no_place_it_is_used_has_a_session_or_a_wait() {
        let store = tempfile::tempdir().unwrap();
        let part = part(store.path());
        let task = TaskId::for_location("p#");
        let (from, child) = (store.path().join("loc"), store.path().join("child"));
        begin(&part, &task, &from).unwrap();
        assert!(part.share(&from, &child));
        assert_eq!(part.shared_origin(&child), Some(from.clone()));

        let mut ended = Vec::new();
        part.end_vacant(|| HashSet::from([child.clone()]), |t| ended.push(t.clone()));
        assert_eq!(part.task_at(&from), None, "the vacant use stayed");
        assert_eq!(part.task_at(&child), Some(task.clone()));
        assert!(ended.is_empty());

        part.wait(&child, 1, Instant::now() + Duration::from_secs(60));
        part.end_vacant(HashSet::new, |t| ended.push(t.clone()));
        assert!(ended.is_empty(), "a create is on its way");

        assert!(part.drop_waits(|_, client, _| client == 1));
        part.end_vacant(HashSet::new, |t| ended.push(t.clone()));
        assert_eq!(ended, [task]);
        assert_eq!(part.task_at(&child), None);
    }

    #[test]
    fn the_author_is_the_innermost_remembered_root() {
        let store = tempfile::tempdir().unwrap();
        let part = part(store.path());
        let author = |name: &str| GitIdentity {
            name: name.to_owned(),
            email: format!("{name}@example.test"),
        };
        part.remember_identity(Path::new("/p"), Some(&author("outer")));
        part.remember_identity(Path::new("/p/in"), Some(&author("inner")));
        let found = part.identity_above(Path::new("/p/in/w"));
        assert_eq!(found, Some(author("inner")));
        part.remember_identity(Path::new("/p/in"), None);
        let found = part.identity_above(Path::new("/p/in/w"));
        assert_eq!(found, Some(author("outer")));
    }
}
