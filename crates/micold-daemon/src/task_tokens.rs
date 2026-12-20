//! The tokens a daemon holds for the work it was handed (#2126 M5b, FR-008 to FR-011, SC-002,
//! SC-004; contracts/work-order.md, research D5 and D6).
//!
//! A holding is **in memory only**: a project's token arrives with a work order, is served over a
//! per-task Unix socket to the git credential helper and the `gh` shim of that task alone, and is
//! dropped when the task ends. Nothing is written to disk, so there is nothing to sweep but the
//! socket directories ([`sweep`], run on start: only those of processes no longer running).
//!
//! A holding lives for a lease ([`HandedToken::lease_secs`], 60 s) that every message from the
//! orchestrator renews ([`TaskTokens::renew`]). With the link down past it, the socket answers
//! with an error naming the token instead of serving a value that may have been revoked (D6).
//!
//! Sub-epic E (#2175, M15/M16) reuses [`TaskTokens::hold`], [`TaskTokens::end`] and the lease for
//! upstream credentials; the session environment goes through
//! [`crate::credential_config::task_env`], the one place that names it.

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use micold_core::scoped_credential::SecretToken;
use micold_core::work_order::{HandedToken, TaskId};

/// The environment variable naming a task (not secret).
pub const TASK_ID_ENV: &str = "MICOLD_TASK_ID";
/// The environment variable naming the host of the forge a task's token is for (not secret): the
/// `gh` shim gives the token for a repository on that host only.
pub const TASK_HOST_ENV: &str = "MICOLD_TASK_HOST";
/// The environment variable naming a task's socket (not secret).
pub const TASK_SOCK_ENV: &str = "MICOLD_TASK_SOCK";

/// What a socket answers a request with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    /// The token of the task's project.
    Token(SecretToken),
    /// No token can be served; the text names the token or the project, never a value.
    Denied(String),
}

/// The environment a task's processes get.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskEnv {
    /// The task's id.
    pub id: String,
    /// The task's socket.
    pub sock: PathBuf,
}

/// One row of what the daemon holds, for the held-tokens view (FR-017). Never a value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeldRow {
    /// The token's name.
    pub token_name: String,
    /// The project the work is for.
    pub project: String,
    /// The task.
    pub task_id: TaskId,
}

struct Holding {
    project: String,
    /// The token's name; `None` for a project no token is mapped to.
    name: Option<String>,
    value: Option<SecretToken>,
    lease: Duration,
    lease_until: Instant,
    sock: PathBuf,
    stop: Arc<std::sync::atomic::AtomicBool>,
    /// The stamp of the last `TokenUpdate`/`TokenRevoke` or order that set this holding's token; 0
    /// for none.
    changed: u64,
}

std::thread_local! {
    /// The stamp of the work order whose holding this thread applies ([`as_of`]); `None` outside one.
    static ORDER_ARRIVED: std::cell::Cell<Option<u64>> = const { std::cell::Cell::new(None) };
}

/// Run `f` as the application of a work order that reached the daemon at `arrived`
/// ([`TaskTokens::stamp`]): a [`TaskTokens::refresh`] in it leaves a token changed after that
/// alone. An order is checked off the message loop, so a `TokenUpdate` read after it can be
/// applied first; the order must not then put the old value back (#2780).
pub fn as_of<R>(arrived: u64, f: impl FnOnce() -> R) -> R {
    /// Puts the thread's earlier stamp back, also when `f` panics: the thread is pooled.
    struct Restore(Option<u64>);
    impl Drop for Restore {
        fn drop(&mut self) {
            ORDER_ARRIVED.with(|cell| cell.set(self.0));
        }
    }
    let _restore = Restore(ORDER_ARRIVED.with(|cell| cell.replace(Some(arrived))));
    f()
}

impl Holding {
    fn answer(&self, now: Instant) -> Answer {
        let Some(name) = &self.name else {
            return Answer::Denied(format!(
                "no GitHub token is mapped to project {}; add one in the orchestrator's settings",
                self.project
            ));
        };
        match &self.value {
            None => Answer::Denied(format!(
                "the GitHub token {name} was removed; work for {} cannot use it",
                self.project
            )),
            Some(_) if now > self.lease_until => Answer::Denied(format!(
                "the lease of the GitHub token {name} ran out: the daemon lost its orchestrator"
            )),
            Some(value) => Answer::Token(value.clone()),
        }
    }
}

type Holdings = Arc<Mutex<HashMap<TaskId, Holding>>>;

fn locked(holdings: &Holdings) -> MutexGuard<'_, HashMap<TaskId, Holding>> {
    holdings.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The longest path a Unix socket can be bound to (`sun_path` is 108 bytes with its NUL).
#[cfg(unix)]
const MAX_SOCKET_PATH: usize = 107;

/// The holdings of one daemon.
pub struct TaskTokens {
    dir: PathBuf,
    holdings: Holdings,
    /// The upstream credentials held for the same tasks (#2175 M16), ended and renewed with them.
    upstreams: Arc<crate::mcp_relay::UpstreamHoldings>,
    /// How many `TokenUpdate`/`TokenRevoke` messages this daemon took: what a test reads to see
    /// that a daemon without work is told nothing (FR-008).
    messages: AtomicU64,
    /// The order in which work orders and token changes reached the daemon ([`Self::stamp`]).
    stamps: AtomicU64,
    /// The next socket directory's number: names are short, and no two tasks ever share one.
    next: AtomicU64,
}

impl TaskTokens {
    /// Holdings whose sockets live under `dir`.
    pub fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            holdings: Holdings::default(),
            upstreams: Arc::default(),
            messages: AtomicU64::new(0),
            stamps: AtomicU64::new(0),
            next: AtomicU64::new(0),
        }
    }

    /// A stamp later than every one before it: taken when a work order is read, so its holding
    /// can be told apart from a token change that came after it ([`as_of`]).
    pub fn stamp(&self) -> u64 {
        self.stamps.fetch_add(1, Ordering::SeqCst) + 1
    }

    /// This daemon's own socket directory: one directory per task while it lives, none after.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The upstream credentials this daemon holds for its tasks.
    pub fn upstreams(&self) -> &Arc<crate::mcp_relay::UpstreamHoldings> {
        &self.upstreams
    }

    /// How many token replacements and revocations this daemon was told of.
    pub fn messages(&self) -> u64 {
        self.messages.load(Ordering::SeqCst)
    }

    /// Holdings in a directory of their own under `base` ([`Self::base_dir`]): `<pid>-<n>`, so a
    /// start can tell a dead process's directory from a live one's ([`sweep`]) and the whole
    /// socket path stays short (a Unix socket's is limited to 107 bytes).
    pub fn in_base(base: &Path) -> Self {
        static PROCESS_DIRS: AtomicU64 = AtomicU64::new(0);
        let n = PROCESS_DIRS.fetch_add(1, Ordering::SeqCst);
        Self::new(base.join(format!("{}-{n}", std::process::id())))
    }

    /// Where a daemon's per-process socket directories go: `<runtime or temp>/micold-tasks-<uid>`.
    pub fn base_dir() -> PathBuf {
        let root = std::env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .filter(|p| p.is_dir())
            .unwrap_or_else(std::env::temp_dir);
        root.join(format!("micold-tasks-{}", user_id()))
    }

    /// Hold `token` for `task` again, keeping its socket (#2126 M6): a second session in a
    /// location joins the task in hand, and the sessions already there keep asking the same
    /// socket, now answered with this value. `None` when `task` holds nothing yet.
    pub fn refresh(
        &self,
        task: &TaskId,
        project: &str,
        token: Option<&HandedToken>,
    ) -> Option<TaskEnv> {
        let arrived = ORDER_ARRIVED.with(std::cell::Cell::get);
        let mut held = locked(&self.holdings);
        let h = held.get_mut(task)?;
        h.project = project.to_owned();
        // An order read before the same token's last change, or before a later order, carries the
        // value from before it (#2780). One naming another token maps the project anew.
        let renamed = token.map(|t| &t.name) != h.name.as_ref();
        if renamed || arrived.is_none_or(|arrived| arrived > h.changed) {
            h.name = token.map(|t| t.name.clone());
            h.value = token.map(|t| t.value.clone());
            h.lease = Duration::from_secs(token.map_or(0, |t| t.lease_secs));
            h.changed = h.changed.max(arrived.unwrap_or(0));
        }
        h.lease_until = Instant::now() + h.lease;
        Some(TaskEnv {
            id: task.to_string(),
            sock: h.sock.clone(),
        })
    }

    /// A holding for `task` of `project`, with its socket; `token` is `None` for a project no
    /// token is mapped to (its socket then answers [`Answer::Denied`] naming the project).
    /// Replaces an earlier holding of the same task.
    pub fn hold(
        &self,
        task: &TaskId,
        project: &str,
        token: Option<&HandedToken>,
    ) -> io::Result<TaskEnv> {
        // The task's upstream holdings are replaced by their own `hold`, which keeps the relay
        // tokens of a credential the task still holds.
        self.drop_holding(task);
        // A number, not a name made of the id: two ids never share a socket, and the path is short.
        let task_dir = self
            .dir
            .join(format!("t{}", self.next.fetch_add(1, Ordering::SeqCst)));
        let sock = task_dir.join("sock");
        #[cfg(unix)]
        if sock.as_os_str().len() > MAX_SOCKET_PATH {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!(
                    "the task socket path {} is {} bytes, over the {MAX_SOCKET_PATH} a Unix socket \
                     can have; point XDG_RUNTIME_DIR at a shorter directory",
                    sock.display(),
                    sock.as_os_str().len()
                ),
            ));
        }
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        serve(&task_dir, &sock, task, &self.holdings, &stop)?;
        let lease = Duration::from_secs(token.map_or(0, |t| t.lease_secs));
        locked(&self.holdings).insert(
            task.clone(),
            Holding {
                project: project.to_owned(),
                name: token.map(|t| t.name.clone()),
                value: token.map(|t| t.value.clone()),
                lease,
                lease_until: Instant::now() + lease,
                sock: sock.clone(),
                stop,
                changed: 0,
            },
        );
        Ok(TaskEnv {
            id: task.to_string(),
            sock,
        })
    }

    /// Drop `task`'s holding and remove its socket directory (FR-009).
    pub fn end(&self, task: &TaskId) {
        self.upstreams.end(task);
        self.drop_holding(task);
    }

    fn drop_holding(&self, task: &TaskId) {
        let held = locked(&self.holdings).remove(task);
        if let Some(held) = held {
            stop(&held);
            if let Some(dir) = held.sock.parent() {
                let _ = std::fs::remove_dir_all(dir);
            }
        }
    }

    /// What `task`'s socket answers at `now`.
    pub fn answer_at(&self, task: &TaskId, now: Instant) -> Answer {
        answer(&self.holdings, task, now)
    }

    /// Replace the value of token `name` for each of `tasks` that holds it (FR-010): the next
    /// answer uses it. A task that holds another token is left alone.
    pub fn update(&self, name: &str, value: &SecretToken, tasks: &[TaskId]) {
        self.messages.fetch_add(1, Ordering::SeqCst);
        let changed = self.stamp();
        let mut held = locked(&self.holdings);
        for task in tasks {
            if let Some(h) = held
                .get_mut(task)
                .filter(|h| h.name.as_deref() == Some(name))
            {
                h.value = Some(value.clone());
                h.lease_until = Instant::now() + h.lease;
                h.changed = changed;
            }
        }
    }

    /// Drop the value of token `name` for each of `tasks`: the socket then answers naming it.
    pub fn revoke(&self, name: &str, tasks: &[TaskId]) {
        self.messages.fetch_add(1, Ordering::SeqCst);
        let changed = self.stamp();
        let mut held = locked(&self.holdings);
        for task in tasks {
            if let Some(h) = held
                .get_mut(task)
                .filter(|h| h.name.as_deref() == Some(name))
            {
                h.value = None;
                h.changed = changed;
            }
        }
    }

    /// Renew every lease: the orchestrator is heard from.
    pub fn renew(&self) {
        self.upstreams.renew();
        let now = Instant::now();
        for h in locked(&self.holdings).values_mut() {
            h.lease_until = now + h.lease;
        }
    }

    /// What is held, never a value.
    pub fn held(&self) -> Vec<HeldRow> {
        let mut rows: Vec<HeldRow> = locked(&self.holdings)
            .iter()
            .filter_map(|(task, h)| {
                Some(HeldRow {
                    token_name: h.name.clone()?,
                    project: h.project.clone(),
                    task_id: task.clone(),
                })
            })
            .collect();
        rows.sort_by(|a, b| a.task_id.cmp(&b.task_id));
        rows
    }

    /// The project `task` holds a token for (or holds none for), when it is held.
    pub fn project_of(&self, task: &TaskId) -> Option<String> {
        locked(&self.holdings).get(task).map(|h| h.project.clone())
    }

    /// The environment of `task`'s holding, when it has one.
    pub fn env_of(&self, task: &TaskId) -> Option<TaskEnv> {
        locked(&self.holdings).get(task).map(|h| TaskEnv {
            id: task.to_string(),
            sock: h.sock.clone(),
        })
    }

    /// Whether `task` has a holding.
    pub fn holds(&self, task: &TaskId) -> bool {
        locked(&self.holdings).contains_key(task)
    }
}

impl Drop for TaskTokens {
    fn drop(&mut self) {
        let tasks: Vec<TaskId> = locked(&self.holdings).keys().cloned().collect();
        for task in tasks {
            self.end(&task);
        }
        let _ = std::fs::remove_dir(&self.dir);
    }
}

fn answer(holdings: &Holdings, task: &TaskId, now: Instant) -> Answer {
    locked(holdings).get(task).map_or_else(
        || Answer::Denied("this task has no GitHub token".to_owned()),
        |h| h.answer(now),
    )
}

/// Remove the socket directories under `base` that a process no longer running left (research
/// D5): the sweep a daemon runs on start, before it serves any task. A directory is `<pid>-<n>`;
/// another daemon of the same user that is alive keeps its own, and anything not named so is
/// leftover of an older layout. Returns how many entries it removed.
pub fn sweep(base: &Path) -> usize {
    let Ok(entries) = std::fs::read_dir(base) else {
        return 0;
    };
    let mut removed = 0;
    for entry in entries.flatten() {
        let path = entry.path();
        let owner = entry
            .file_name()
            .to_str()
            .and_then(|name| name.split('-').next()?.parse::<u32>().ok());
        if owner.is_some_and(process_is_alive) {
            continue;
        }
        let gone = if path.is_dir() {
            std::fs::remove_dir_all(&path)
        } else {
            std::fs::remove_file(&path)
        };
        removed += usize::from(gone.is_ok());
    }
    removed
}

/// Whether process `pid` exists (a process of another user does, too: `EPERM`).
#[cfg(unix)]
fn process_is_alive(pid: u32) -> bool {
    let Ok(pid) = libc::pid_t::try_from(pid) else {
        return false;
    };
    // SAFETY: signal 0 only checks that the process exists; it sends nothing.
    unsafe {
        libc::kill(pid, 0) == 0 || io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
    }
}

#[cfg(not(unix))]
fn process_is_alive(_pid: u32) -> bool {
    false
}

#[cfg(unix)]
fn user_id() -> u32 {
    // SAFETY: `getuid` has no preconditions and cannot fail.
    unsafe { libc::getuid() }
}

#[cfg(not(unix))]
fn user_id() -> u32 {
    0
}

/// What the helper and the shim send, and the reply's prefixes.
const REQUEST: &str = "get\n";
const TOKEN_PREFIX: &str = "token ";
const ERROR_PREFIX: &str = "error ";

/// Ask the task socket at `sock` for its token: what the credential helper and the `gh` shim
/// run. The error text names the missing token or the reason, never a value.
#[cfg(unix)]
pub fn ask(sock: &Path) -> Result<SecretToken, String> {
    use std::io::{Read, Write};
    use std::os::unix::net::UnixStream;
    let timeout = Some(Duration::from_secs(5));
    let mut stream = UnixStream::connect(sock)
        .map_err(|e| format!("the task's token socket is not reachable: {e}"))?;
    let _ = stream.set_read_timeout(timeout);
    let _ = stream.set_write_timeout(timeout);
    stream
        .write_all(REQUEST.as_bytes())
        .map_err(|e| format!("the task's token socket did not take the request: {e}"))?;
    let mut reply = String::new();
    stream
        .read_to_string(&mut reply)
        .map_err(|e| format!("the task's token socket did not answer: {e}"))?;
    let reply = reply.trim_end_matches('\n');
    if let Some(value) = reply.strip_prefix(TOKEN_PREFIX) {
        Ok(SecretToken::new(value))
    } else {
        Err(reply
            .strip_prefix(ERROR_PREFIX)
            .unwrap_or("the task's token socket answered nothing")
            .to_owned())
    }
}

/// Without Unix sockets no task socket exists.
#[cfg(not(unix))]
pub fn ask(_sock: &Path) -> Result<SecretToken, String> {
    Err("per-task tokens need Unix sockets, which this platform lacks".to_owned())
}

#[cfg(unix)]
fn serve(
    task_dir: &Path,
    sock: &Path,
    task: &TaskId,
    holdings: &Holdings,
    stop: &Arc<std::sync::atomic::AtomicBool>,
) -> io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    use std::os::unix::net::UnixListener;
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(task_dir)?;
    let _ = std::fs::remove_file(sock);
    let listener = UnixListener::bind(sock)?;
    let (holdings, task, stop) = (Arc::clone(holdings), task.clone(), Arc::clone(stop));
    std::thread::Builder::new()
        .name("task-token-socket".to_owned())
        .spawn(move || {
            for conn in listener.incoming() {
                if stop.load(std::sync::atomic::Ordering::SeqCst) {
                    return;
                }
                if let Ok(conn) = conn {
                    reply(conn, &holdings, &task);
                }
            }
        })?;
    Ok(())
}

#[cfg(unix)]
fn reply(mut conn: std::os::unix::net::UnixStream, holdings: &Holdings, task: &TaskId) {
    use std::io::{BufRead, BufReader, Write};
    let _ = conn.set_read_timeout(Some(Duration::from_secs(2)));
    let mut line = String::new();
    if BufReader::new(&conn).read_line(&mut line).is_err() || line != REQUEST {
        return;
    }
    let text = match answer(holdings, task, Instant::now()) {
        Answer::Token(value) => format!("{TOKEN_PREFIX}{}\n", value.expose()),
        Answer::Denied(why) => format!("{ERROR_PREFIX}{}\n", why.replace('\n', " ")),
    };
    let _ = conn.write_all(text.as_bytes());
}

#[cfg(not(unix))]
fn serve(
    _task_dir: &Path,
    _sock: &Path,
    _task: &TaskId,
    _holdings: &Holdings,
    _stop: &Arc<std::sync::atomic::AtomicBool>,
) -> io::Result<()> {
    Ok(())
}

/// Stop `held`'s socket thread: flag it, then connect once so its `accept` returns.
fn stop(held: &Holding) {
    held.stop.store(true, std::sync::atomic::Ordering::SeqCst);
    #[cfg(unix)]
    {
        let _ = std::os::unix::net::UnixStream::connect(&held.sock);
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    const SECRET_A: &str = "ghp_secret_for_project_one";
    const SECRET_B: &str = "ghp_secret_for_project_two";

    fn handed(name: &str, value: &str) -> HandedToken {
        HandedToken::new(name, SecretToken::new(value))
    }

    fn tokens() -> (tempfile::TempDir, TaskTokens) {
        let dir = tempfile::tempdir().unwrap();
        let tokens = TaskTokens::new(dir.path().join("tasks"));
        (dir, tokens)
    }

    fn served(env: &TaskEnv) -> Result<String, String> {
        ask(&env.sock).map(|t| t.expose().to_owned())
    }

    #[test]
    fn a_task_socket_serves_its_own_token_and_never_another_tasks() {
        let (_dir, tokens) = tokens();
        let (p1, p2) = (TaskId::new("t1"), TaskId::new("t2"));
        let e1 = tokens
            .hold(&p1, "remote:github.com/a/one", Some(&handed("a", SECRET_A)))
            .unwrap();
        let e2 = tokens
            .hold(&p2, "remote:github.com/b/two", Some(&handed("b", SECRET_B)))
            .unwrap();
        assert_ne!(e1.sock, e2.sock);
        assert_eq!(served(&e1).as_deref(), Ok(SECRET_A));
        assert_eq!(served(&e2).as_deref(), Ok(SECRET_B));
    }

    /// #2126 M6: a second session in a location re-holds the location's task; the first
    /// session's socket stays and answers the new value.
    #[test]
    fn holding_a_task_again_keeps_its_socket_and_serves_the_new_value() {
        let (_dir, tokens) = tokens();
        let task = TaskId::new("location:d1:p#");
        assert!(tokens.refresh(&task, "p", None).is_none());
        let first = tokens
            .hold(&task, "p", Some(&handed("a", SECRET_A)))
            .unwrap();
        let again = tokens
            .refresh(&task, "p", Some(&handed("b", SECRET_B)))
            .unwrap();
        assert_eq!(first.sock, again.sock);
        assert_eq!(served(&first).as_deref(), Ok(SECRET_B));
        assert_eq!(tokens.held()[0].token_name, "b");
    }

    #[test]
    fn a_project_without_a_token_is_told_so_by_name() {
        let (_dir, tokens) = tokens();
        let env = tokens
            .hold(&TaskId::new("t"), "remote:github.com/c/three", None)
            .unwrap();
        let why = served(&env).unwrap_err();
        assert!(why.contains("remote:github.com/c/three"), "{why}");
    }

    #[test]
    fn ending_a_task_removes_its_holding_and_its_socket() {
        let (_dir, tokens) = tokens();
        let task = TaskId::new("t1");
        let env = tokens
            .hold(&task, "p", Some(&handed("a", SECRET_A)))
            .unwrap();
        assert!(env.sock.exists());
        tokens.end(&task);
        assert!(!tokens.holds(&task));
        assert!(!env.sock.exists(), "the socket is gone");
        assert!(served(&env).is_err());
        assert!(matches!(
            tokens.answer_at(&task, Instant::now()),
            Answer::Denied(_)
        ));
    }

    #[test]
    fn an_update_takes_effect_on_the_next_answer_and_a_revoke_names_the_token() {
        let (_dir, tokens) = tokens();
        let task = TaskId::new("t1");
        let env = tokens
            .hold(&task, "p", Some(&handed("a", SECRET_A)))
            .unwrap();
        tokens.update(
            "a",
            &SecretToken::new(SECRET_B),
            std::slice::from_ref(&task),
        );
        assert_eq!(served(&env).as_deref(), Ok(SECRET_B));
        // Another token's update does not reach this task.
        tokens.update(
            "other",
            &SecretToken::new("zzz"),
            std::slice::from_ref(&task),
        );
        assert_eq!(served(&env).as_deref(), Ok(SECRET_B));
        tokens.revoke("a", &[task]);
        let why = served(&env).unwrap_err();
        assert!(why.contains("token a") && !why.contains(SECRET_B), "{why}");
    }

    /// #2780: a work order read before a token change and applied after it does not put the old
    /// value back; one read after the change is applied.
    #[test]
    fn an_order_read_before_a_token_change_does_not_undo_it() {
        let (_dir, tokens) = tokens();
        let task = TaskId::new("location:d1:p#");
        let env = tokens
            .hold(&task, "p", Some(&handed("a", SECRET_A)))
            .unwrap();
        let arrived = tokens.stamp();
        tokens.update(
            "a",
            &SecretToken::new(SECRET_B),
            std::slice::from_ref(&task),
        );
        as_of(arrived, || {
            tokens.refresh(&task, "p", Some(&handed("a", SECRET_A)))
        })
        .unwrap();
        assert_eq!(served(&env).as_deref(), Ok(SECRET_B), "the update stands");

        let stale = tokens.stamp();
        tokens.revoke("a", std::slice::from_ref(&task));
        as_of(stale, || {
            tokens.refresh(&task, "p", Some(&handed("a", SECRET_A)))
        })
        .unwrap();
        assert!(served(&env).is_err(), "the revoke stands");

        let later = tokens.stamp();
        as_of(later, || {
            tokens.refresh(&task, "p", Some(&handed("c", SECRET_A)))
        })
        .unwrap();
        assert_eq!(served(&env).as_deref(), Ok(SECRET_A));
        assert_eq!(tokens.held()[0].token_name, "c");

        // Of two orders, the one read first never undoes the later one (a retried order).
        let (first, second) = (tokens.stamp(), tokens.stamp());
        as_of(second, || {
            tokens.refresh(&task, "p", Some(&handed("c", SECRET_B)))
        })
        .unwrap();
        as_of(first, || {
            tokens.refresh(&task, "p", Some(&handed("c", SECRET_A)))
        })
        .unwrap();
        assert_eq!(
            served(&env).as_deref(),
            Ok(SECRET_B),
            "the later order stands"
        );
    }

    #[test]
    fn the_lease_is_sixty_seconds_and_renewed_by_the_orchestrator() {
        let (_dir, tokens) = tokens();
        let task = TaskId::new("t1");
        tokens
            .hold(&task, "p", Some(&handed("a", SECRET_A)))
            .unwrap();
        let now = Instant::now();
        assert!(matches!(
            tokens.answer_at(&task, now + Duration::from_secs(59)),
            Answer::Token(_)
        ));
        let Answer::Denied(why) = tokens.answer_at(&task, now + Duration::from_secs(61)) else {
            panic!("an expired lease serves nothing");
        };
        assert!(why.contains("token a"), "{why}");
        tokens.renew();
        assert!(matches!(
            tokens.answer_at(&task, Instant::now() + Duration::from_secs(59)),
            Answer::Token(_)
        ));
    }

    #[test]
    fn the_sweep_removes_every_leftover_socket_directory() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().join("tasks");
        std::fs::create_dir_all(base.join("old-task")).unwrap();
        std::fs::write(base.join("old-task/sock"), b"").unwrap();
        assert_eq!(sweep(&base), 1);
        assert!(std::fs::read_dir(&base).unwrap().next().is_none());
        assert_eq!(sweep(&dir.path().join("missing")), 0);
    }

    /// A directory under `root` so that it is as long as `len` bytes (or `root` itself, if longer).
    fn padded(root: &Path, len: usize) -> PathBuf {
        let have = root.as_os_str().len();
        if have + 2 >= len {
            return root.to_path_buf();
        }
        let dir = root.join("x".repeat(len - have - 1));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// F1 (review A): `/run/user/1000` is 13 bytes, and a socket path may be 107.
    #[test]
    fn real_task_ids_under_a_run_user_sized_root_fit_a_socket_path() {
        let tmp = tempfile::tempdir().unwrap();
        let base = padded(tmp.path(), "/run/user/1000/micold-tasks-1000".len());
        let tokens = TaskTokens::in_base(&base);
        for _ in 0..2 {
            let task = TaskId::generate();
            let env = tokens
                .hold(&task, "p", Some(&handed("a", SECRET_A)))
                .expect("the socket path fits");
            assert!(env.sock.as_os_str().len() <= 107, "{:?}", env.sock);
            assert_eq!(served(&env).as_deref(), Ok(SECRET_A));
        }
    }

    /// F8 (review A): ids differing only in a character a path name cannot carry stay apart.
    #[test]
    fn ids_that_differ_only_by_an_unsafe_character_get_sockets_of_their_own() {
        let (_dir, tokens) = tokens();
        let one = tokens
            .hold(&TaskId::new("a.b"), "p1", Some(&handed("a", SECRET_A)))
            .unwrap();
        let two = tokens
            .hold(&TaskId::new("a_b"), "p2", Some(&handed("b", SECRET_B)))
            .unwrap();
        assert_ne!(one.sock, two.sock);
        assert_eq!(served(&one).as_deref(), Ok(SECRET_A));
        assert_eq!(served(&two).as_deref(), Ok(SECRET_B));
    }

    /// F5 (review A): a start removes what a dead process left, never a live daemon's sockets.
    #[test]
    fn the_sweep_spares_a_live_process_and_removes_a_dead_one() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().join("tasks");
        let mut child = std::process::Command::new("true").spawn().unwrap();
        let dead = child.id();
        child.wait().unwrap();
        let live = format!("{}-0", std::process::id());
        for name in [live.clone(), format!("{dead}-0"), "stray".to_owned()] {
            std::fs::create_dir_all(base.join(&name)).unwrap();
            std::fs::write(base.join(&name).join("sock"), b"").unwrap();
        }
        assert_eq!(sweep(&base), 2);
        assert!(
            base.join(&live).join("sock").exists(),
            "a live daemon's dir"
        );
        assert!(!base.join(format!("{dead}-0")).exists());
        assert!(!base.join("stray").exists());
    }

    #[test]
    fn no_value_is_written_to_disk() {
        let (dir, tokens) = tokens();
        let task = TaskId::new("t1");
        tokens
            .hold(&task, "p", Some(&handed("a", SECRET_A)))
            .unwrap();
        tokens.update("a", &SecretToken::new(SECRET_B), &[task]);
        let mut found = Vec::new();
        scan(dir.path(), &mut found);
        assert!(found.is_empty(), "values on disk: {found:?}");
        assert_eq!(held_names(&tokens), ["a"]);
    }

    fn held_names(tokens: &TaskTokens) -> Vec<String> {
        tokens.held().into_iter().map(|r| r.token_name).collect()
    }

    fn scan(dir: &Path, found: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                scan(&path, found);
            } else if std::fs::read(&path).is_ok_and(|b| {
                let text = String::from_utf8_lossy(&b).into_owned();
                text.contains(SECRET_A) || text.contains(SECRET_B)
            }) {
                found.push(path);
            }
        }
    }

    #[test]
    fn the_socket_directory_is_private_to_the_user() {
        use std::os::unix::fs::PermissionsExt;
        let (_dir, tokens) = tokens();
        let env = tokens
            .hold(&TaskId::new("t1"), "p", Some(&handed("a", SECRET_A)))
            .unwrap();
        let mode = std::fs::metadata(env.sock.parent().unwrap())
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o077, 0, "{mode:o}");
    }
}
