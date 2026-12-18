//! The orchestrator's book of tasks it handed to a daemon (#2126 M9, D10, FR-023): which tasks a
//! daemon holds, and what a restart of the daemon did to them. A daemon outside local mode keeps
//! nothing between runs, so when a link returns announcing another `boot_id` every task it held
//! is gone with the process:
//!
//! - a task still in its setup phase (`Pending`: the order was sent, no answer came) is idempotent
//!   and is re-sent with a fresh token ([`TaskBook::resend`]);
//! - a task that was running becomes `Interrupted`: an agent re-run repeats prompts and costs
//!   money, so the user is told which task needs a restart and restarts it ([`TaskBook::restart`]).
//!
//! Rows hold ids and names, never a token value (#2309, FR-012). With a SQL store the book writes
//! through to it on every change and is loaded from it at start ([`TaskBook::attach`]), so a
//! replaced orchestrator still lists a running task and still tells a restarted daemon from a new
//! one. Without one it is in memory only. A daemon whose boot id was never seen counts as
//! restarted: its placed projects are listed again, as #2299 needs.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc, Mutex};

use micold_core::project_identity::ProjectIdentity;
use micold_core::work_order::TaskId;

use super::db::task_book::{SavedTaskBook, SqlTaskBookStore};

/// Where a task stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskState {
    /// The order was sent and not answered yet (setup phase).
    Pending,
    /// The daemon holds the task and its sessions run.
    Running,
    /// The daemon restarted: nothing of the task is left there.
    Interrupted,
}

impl TaskState {
    /// The name the SQL store keeps (migration 0013).
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Running => "running",
            Self::Interrupted => "interrupted",
        }
    }

    /// The state kept under `name`; `None` for a name no version wrote.
    pub fn parse(name: &str) -> Option<Self> {
        [Self::Pending, Self::Running, Self::Interrupted]
            .into_iter()
            .find(|state| state.as_str() == name)
    }
}

/// One task of one daemon.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskRow {
    /// The daemon holding it.
    pub daemon: String,
    /// The task's id.
    pub task: TaskId,
    /// The project's id on the wire.
    pub project: String,
    /// The project's identity, to build its order again.
    pub identity: ProjectIdentity,
    /// The project's path on the daemon, which a stateless daemon forgot with its restart.
    pub path: PathBuf,
    /// The location's directory (empty for the project's own checkout).
    pub dir: String,
    /// Where it stands.
    pub state: TaskState,
    /// The daemon restarted while the order was pending: it is to be sent again, once
    /// ([`TaskBook::take_resend`]).
    pub restarted: bool,
}

#[derive(Default)]
struct Inner {
    boots: BTreeMap<String, String>,
    rows: BTreeMap<(String, String), TaskRow>,
}

/// One change on its way to the store.
enum Write {
    Put(TaskRow),
    Delete(String, TaskId),
    Boot(String, String),
    /// The daemon is forgotten: queued behind its earlier changes, so none lands after it.
    Forget(String),
    /// Answered once every change before it is written.
    Flush(mpsc::Sender<()>),
}

/// The thread that writes the changes in order: the store blocks on its own runtime, which the
/// async tasks that change the book must not.
struct Writer {
    queue: mpsc::Sender<Write>,
    thread: std::thread::JoinHandle<()>,
}

impl Writer {
    fn start(store: Arc<SqlTaskBookStore>) -> Self {
        let (queue, changes) = mpsc::channel::<Write>();
        let thread = std::thread::spawn(move || {
            for change in changes {
                let done = match change {
                    Write::Put(row) => store.put(&row),
                    Write::Delete(daemon, task) => store.delete(&daemon, &task),
                    Write::Boot(daemon, boot) => store.put_boot(&daemon, &boot),
                    Write::Forget(daemon) => store.forget_daemon(&daemon),
                    Write::Flush(answer) => {
                        let _ = answer.send(());
                        Ok(())
                    }
                };
                // Not fatal: the next change to that row writes it again (research D6).
                if let Err(error) = done {
                    tracing::warn!(%error, "the task book was not saved");
                }
            }
        });
        Self { queue, thread }
    }
}

/// See the module documentation.
#[derive(Default)]
pub struct TaskBook {
    inner: Mutex<Inner>,
    writer: Mutex<Option<Writer>>,
    on_end: Mutex<Option<EndHook>>,
}

/// What runs when a task ends.
type EndHook = std::sync::Arc<dyn Fn(&str, &str) + Send + Sync>;

impl Drop for TaskBook {
    /// Writes what is still queued before the process lets go of the store.
    fn drop(&mut self) {
        let writer = self
            .writer
            .get_mut()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take();
        if let Some(Writer { queue, thread }) = writer {
            drop(queue);
            let _ = thread.join();
        }
    }
}

impl TaskBook {
    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Keep the book in `store` from now on, starting from what it saved (FR-006). Called once,
    /// at start, before any link is served; a second call changes nothing.
    pub fn attach(&self, store: Arc<SqlTaskBookStore>, saved: SavedTaskBook) {
        // Always `inner` before `writer`, as every change does.
        let mut inner = self.lock();
        let mut writer = self
            .writer
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if writer.is_some() {
            return;
        }
        for row in saved.rows {
            inner.rows.insert(key(&row.daemon, &row.task), row);
        }
        inner.boots.extend(saved.boots);
        *writer = Some(Writer::start(store));
    }

    /// Wait until every change made so far is written (tests, and a clean stop).
    pub fn flush(&self) {
        let (answer, done) = mpsc::channel();
        if self.write(Write::Flush(answer)) {
            let _ = done.recv();
        }
    }

    /// Queue `change` for the store; `false` when the book has none.
    fn write(&self, change: Write) -> bool {
        self.writer
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .as_ref()
            .is_some_and(|writer| writer.queue.send(change).is_ok())
    }

    fn put(&self, row: &TaskRow) {
        self.write(Write::Put(row.clone()));
    }

    /// An order for `task` was sent to `daemon`.
    pub fn begin(
        &self,
        daemon: &str,
        task: &TaskId,
        project: &str,
        identity: &ProjectIdentity,
        path: &Path,
        dir: &str,
    ) {
        let row = TaskRow {
            daemon: daemon.to_owned(),
            task: task.clone(),
            project: project.to_owned(),
            identity: identity.clone(),
            path: path.to_path_buf(),
            dir: dir.to_owned(),
            state: TaskState::Pending,
            restarted: false,
        };
        let mut inner = self.lock();
        self.put(&row);
        inner.rows.insert(key(daemon, task), row);
    }

    /// The daemon answered the order and holds the task.
    pub fn running(&self, daemon: &str, task: &TaskId) {
        if let Some(row) = self.lock().rows.get_mut(&key(daemon, task)) {
            row.state = TaskState::Running;
            self.put(row);
        }
    }

    /// The task is over (or was refused): forget it.
    pub fn end(&self, daemon: &str, task: &TaskId) {
        let removed = {
            let mut inner = self.lock();
            let removed = inner.rows.remove(&key(daemon, task)).is_some();
            if removed {
                self.write(Write::Delete(daemon.to_owned(), task.clone()));
            }
            removed
        };
        if removed {
            self.ended(daemon, [task.as_str()]);
        }
    }

    /// Run the end hook for `tasks` of `daemon`.
    fn ended<'a>(&self, daemon: &str, tasks: impl IntoIterator<Item = &'a str>) {
        let hook = self.on_end.lock().expect("end hook lock").clone();
        if let Some(hook) = hook {
            for task in tasks {
                hook(daemon, task);
            }
        }
    }

    /// Run `hook` with the daemon and task id whenever a task ends or its daemon is forgotten
    /// (#2051: its edge grants are revoked).
    pub fn on_end(&self, hook: impl Fn(&str, &str) + Send + Sync + 'static) {
        *self.on_end.lock().expect("end hook lock") = Some(std::sync::Arc::new(hook));
    }

    /// `daemon` announced `boot_id`. A changed one means the daemon restarted: its running tasks
    /// become interrupted, and the tasks interrupted by it and the setup-phase ones to re-send are
    /// returned as `(interrupted, resend)`. The first boot seen, and a daemon that announces none
    /// (an older one), change nothing.
    pub fn observe_boot(
        &self,
        daemon: &str,
        boot_id: Option<&str>,
    ) -> (Vec<TaskRow>, Vec<TaskRow>) {
        let (interrupted, resend, _) = self.observe_restart(daemon, boot_id);
        (interrupted, resend)
    }

    /// [`Self::observe_boot`], and whether the daemon restarted (it announced another `boot_id`
    /// than the one seen before), which the orchestrator answers by listing its placed projects
    /// to it again.
    pub fn observe_restart(
        &self,
        daemon: &str,
        boot_id: Option<&str>,
    ) -> (Vec<TaskRow>, Vec<TaskRow>, bool) {
        let Some(boot_id) = boot_id else {
            return (Vec::new(), Vec::new(), false);
        };
        let mut inner = self.lock();
        let previous = inner.boots.insert(daemon.to_owned(), boot_id.to_owned());
        if previous.as_deref() == Some(boot_id) {
            return (Vec::new(), Vec::new(), false);
        }
        self.write(Write::Boot(daemon.to_owned(), boot_id.to_owned()));
        let (mut interrupted, mut resend) = (Vec::new(), Vec::new());
        for row in inner.rows.values_mut().filter(|r| r.daemon == daemon) {
            match row.state {
                TaskState::Running => {
                    row.state = TaskState::Interrupted;
                    self.put(row);
                    interrupted.push(row.clone());
                }
                TaskState::Pending => {
                    row.restarted = true;
                    self.put(row);
                    resend.push(row.clone());
                }
                TaskState::Interrupted => {}
            }
        }
        (interrupted, resend, true)
    }

    /// Forget `daemon`'s rows and boot id (the daemon is forgotten). The store's rows go through
    /// the writer queue, behind the changes already queued, so a late `Put` or `Boot` cannot
    /// bring them back after the cascade of `SqlSetupStore::forget_daemon`.
    pub fn forget_daemon(&self, daemon: &str) {
        let mut gone = Vec::new();
        {
            let mut inner = self.lock();
            inner.rows.retain(|(d, t), _| {
                let keep = d != daemon;
                if !keep {
                    gone.push(t.clone());
                }
                keep
            });
            inner.boots.remove(daemon);
            self.write(Write::Forget(daemon.to_owned()));
        }
        self.ended(daemon, gone.iter().map(String::as_str));
    }

    /// The tasks of `daemon` that a restart interrupted (every daemon with `None`).
    pub fn interrupted(&self, daemon: Option<&str>) -> Vec<TaskRow> {
        self.lock()
            .rows
            .values()
            .filter(|r| r.state == TaskState::Interrupted && daemon.is_none_or(|d| r.daemon == d))
            .cloned()
            .collect()
    }

    /// The location tasks of the project `identity` on every daemon, in any state: a running one
    /// holds the token, a pending one starts a session with it, and an interrupted one (a restart
    /// listed it) may have sessions the restarted daemon resumed on its own (#2614).
    pub fn held_of(&self, identity: &str) -> Vec<TaskRow> {
        self.lock()
            .rows
            .values()
            .filter(|r| r.task.is_location() && r.identity.as_str() == identity)
            .cloned()
            .collect()
    }

    /// The work-order task (not a location's) `daemon` holds for project `identity` in the worktree
    /// directory `dir`: a session there gets its upstreams from that order (#2630, FR-005).
    pub fn work_order_at(&self, daemon: &str, identity: &str, dir: &str) -> Option<TaskRow> {
        self.lock()
            .rows
            .values()
            .find(|r| {
                !r.task.is_location()
                    && r.daemon == daemon
                    && r.identity.as_str() == identity
                    && r.dir == dir
            })
            .cloned()
    }

    /// The user restarts an interrupted task: its row, now pending again; `None` when it is not
    /// interrupted (a second click, a task already restarted).
    pub fn restart(&self, daemon: &str, task: &TaskId) -> Option<TaskRow> {
        let mut inner = self.lock();
        let row = inner.rows.get_mut(&key(daemon, task))?;
        (row.state == TaskState::Interrupted).then(|| {
            row.state = TaskState::Pending;
            self.put(row);
            row.clone()
        })
    }

    /// Whether `task`'s pending order was cut by a restart of `daemon` and is to be sent again;
    /// true once per restart.
    pub fn take_resend(&self, daemon: &str, task: &TaskId) -> bool {
        self.lock()
            .rows
            .get_mut(&key(daemon, task))
            .is_some_and(|row| {
                let taken = std::mem::take(&mut row.restarted);
                if taken {
                    self.put(row);
                }
                taken
            })
    }

    /// A restart of `task` failed before the daemon held it: it is interrupted again, so the user
    /// can try once more.
    pub fn interrupted_again(&self, daemon: &str, task: &TaskId) {
        if let Some(row) = self.lock().rows.get_mut(&key(daemon, task)) {
            row.state = TaskState::Interrupted;
            row.restarted = false;
            self.put(row);
        }
    }

    /// A restart of `row`'s task failed: put the row back, interrupted, for another try, unless
    /// the book holds a row under that id again (`hold_location` began the location's live task
    /// before the failure), which it must not overwrite.
    pub fn restore_interrupted(&self, row: &TaskRow) {
        let mut inner = self.lock();
        let k = key(&row.daemon, &row.task);
        if inner.rows.contains_key(&k) {
            return;
        }
        let mut row = row.clone();
        row.state = TaskState::Interrupted;
        row.restarted = false;
        self.put(&row);
        inner.rows.insert(k, row);
    }

    /// Setup-phase rows of `daemon` still pending, for a re-send after a restart.
    pub fn resend(&self, daemon: &str) -> Vec<TaskRow> {
        self.lock()
            .rows
            .values()
            .filter(|r| r.daemon == daemon && r.state == TaskState::Pending)
            .cloned()
            .collect()
    }
}

fn key(daemon: &str, task: &TaskId) -> (String, String) {
    (daemon.to_owned(), task.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task(n: &str) -> TaskId {
        TaskId::for_location(n)
    }

    fn begin(book: &TaskBook, daemon: &str, name: &str, project: &str, dir: &str) {
        book.begin(
            daemon,
            &task(name),
            project,
            &ProjectIdentity::default(),
            Path::new("/p"),
            dir,
        );
    }

    /// #2630 T008: a work order's task is found by its worktree directory; a location's task, or
    /// another directory, daemon or project, is not.
    #[test]
    fn work_order_at_finds_the_work_order_task_of_a_worktree_dir() {
        let book = TaskBook::default();
        let project = ProjectIdentity::new("remote:x/y").unwrap();
        let order = TaskId::new("order-1");
        book.begin("d1", &order, "d1:p", &project, Path::new("/p"), "w1");
        book.begin("d1", &task("loc"), "d1:p", &project, Path::new("/p"), "w2");
        let found = book.work_order_at("d1", "remote:x/y", "w1").map(|r| r.task);
        assert_eq!(found, Some(order));
        assert_eq!(
            book.work_order_at("d1", "remote:x/y", "w2"),
            None,
            "a location task"
        );
        assert_eq!(
            book.work_order_at("d1", "remote:x/y", "w3"),
            None,
            "another dir"
        );
        assert_eq!(
            book.work_order_at("d2", "remote:x/y", "w1"),
            None,
            "another daemon"
        );
        assert_eq!(
            book.work_order_at("d1", "remote:x/z", "w1"),
            None,
            "another project"
        );
    }

    #[test]
    fn the_end_hook_runs_for_a_removed_row_only_and_for_a_forgotten_daemon() {
        let book = TaskBook::default();
        let ended = std::sync::Arc::new(Mutex::new(Vec::new()));
        let seen = std::sync::Arc::clone(&ended);
        book.on_end(move |d, t| seen.lock().unwrap().push(format!("{d}/{t}")));
        begin(&book, "d1", "a", "d1:p", "w1");
        begin(&book, "d2", "a", "d2:p", "w1");
        begin(&book, "d2", "b", "d2:p", "w2");
        book.end("d3", &task("a"));
        assert!(ended.lock().unwrap().is_empty(), "no row, no hook");
        book.end("d1", &task("a"));
        book.end("d1", &task("a"));
        book.forget_daemon("d2");
        let mut ended = ended.lock().unwrap().clone();
        ended.sort();
        let a = task("a");
        let b = task("b");
        assert_eq!(
            ended,
            vec![
                format!("d1/{}", a.as_str()),
                format!("d2/{}", a.as_str()),
                format!("d2/{}", b.as_str()),
            ]
        );
    }

    #[test]
    fn a_failed_restart_puts_the_row_back_but_never_over_a_live_one() {
        let book = TaskBook::default();
        begin(&book, "d1", "a", "d1:p", "w1");
        book.running("d1", &task("a"));
        book.observe_boot("d1", Some("boot-1"));
        book.observe_boot("d1", Some("boot-2"));
        let row = book.restart("d1", &task("a")).unwrap();
        book.end("d1", &task("a"));
        // the live task of the location began under the same id before the failure
        begin(&book, "d1", "a", "d1:p", "w1");
        book.running("d1", &task("a"));
        book.restore_interrupted(&row);
        assert!(book.interrupted(Some("d1")).is_empty());
        book.end("d1", &task("a"));
        book.restore_interrupted(&row);
        assert_eq!(book.interrupted(Some("d1")).len(), 1);
    }

    #[test]
    fn a_changed_boot_id_interrupts_running_tasks_and_hands_back_the_pending_ones() {
        let book = TaskBook::default();
        assert_eq!(book.observe_boot("d1", Some("boot-1")), (vec![], vec![]));
        begin(&book, "d1", "a", "d1:p", "w1");
        book.running("d1", &task("a"));
        begin(&book, "d1", "b", "d1:p", "w2");
        begin(&book, "d2", "c", "d2:p", "w3");
        book.running("d2", &task("c"));
        let (interrupted, resend) = book.observe_boot("d1", Some("boot-2"));
        assert_eq!(interrupted.len(), 1);
        assert_eq!(interrupted[0].task, task("a"));
        assert_eq!(interrupted[0].state, TaskState::Interrupted);
        assert_eq!(resend.len(), 1);
        assert_eq!(resend[0].task, task("b"));
        assert_eq!(
            book.interrupted(Some("d2")),
            vec![],
            "another daemon is untouched"
        );
        assert_eq!(book.interrupted(None).len(), 1);
    }

    #[test]
    fn the_same_boot_id_and_an_older_daemon_change_nothing() {
        let book = TaskBook::default();
        book.observe_boot("d1", Some("boot-1"));
        begin(&book, "d1", "a", "d1:p", "w1");
        book.running("d1", &task("a"));
        assert_eq!(book.observe_boot("d1", Some("boot-1")), (vec![], vec![]));
        assert_eq!(book.observe_boot("d1", None), (vec![], vec![]));
        assert!(book.interrupted(None).is_empty());
    }

    #[test]
    fn a_restart_makes_a_task_pending_once() {
        let book = TaskBook::default();
        book.observe_boot("d1", Some("boot-1"));
        begin(&book, "d1", "a", "d1:p", "w1");
        book.running("d1", &task("a"));
        book.observe_boot("d1", Some("boot-2"));
        let row = book.restart("d1", &task("a")).expect("interrupted");
        assert_eq!(row.state, TaskState::Pending);
        assert_eq!(book.restart("d1", &task("a")), None, "a second click");
        assert!(book.interrupted(None).is_empty());
        book.running("d1", &task("a"));
        book.end("d1", &task("a"));
        assert!(book.resend("d1").is_empty());
    }

    #[test]
    fn a_pending_order_cut_by_a_restart_is_sent_again_once() {
        let book = TaskBook::default();
        book.observe_boot("d1", Some("boot-1"));
        begin(&book, "d1", "a", "d1:p", "w1");
        assert!(!book.take_resend("d1", &task("a")), "no restart yet");
        book.observe_boot("d1", Some("boot-2"));
        assert!(book.take_resend("d1", &task("a")));
        assert!(!book.take_resend("d1", &task("a")), "once per restart");
        book.restart("d1", &task("zz"));
        book.running("d1", &task("a"));
        book.observe_boot("d1", Some("boot-3"));
        book.restart("d1", &task("a"));
        book.interrupted_again("d1", &task("a"));
        assert_eq!(
            book.interrupted(None).len(),
            1,
            "a failed restart can be tried again"
        );
    }

    #[test]
    fn a_failed_restart_does_not_leave_a_pending_re_send_behind() {
        let book = TaskBook::default();
        book.observe_boot("d1", Some("boot-1"));
        begin(&book, "d1", "a", "d1:p", "w1");
        book.observe_boot("d1", Some("boot-2"));
        book.interrupted_again("d1", &task("a"));
        assert!(
            !book.take_resend("d1", &task("a")),
            "an interrupted task is not re-sent"
        );
    }

    #[test]
    fn an_ended_task_is_not_interrupted_by_a_restart() {
        let book = TaskBook::default();
        book.observe_boot("d1", Some("boot-1"));
        begin(&book, "d1", "a", "d1:p", "w1");
        book.running("d1", &task("a"));
        book.end("d1", &task("a"));
        assert_eq!(book.observe_boot("d1", Some("boot-2")), (vec![], vec![]));
    }

    use micold_core::orchestrator::TenantId;

    use crate::orchestrator::db::StoreHandle;

    /// A book over a sqlite store in `dir`, loaded as an orchestrator start does.
    fn kept(dir: &Path) -> TaskBook {
        let store = Arc::new(SqlTaskBookStore::new(
            StoreHandle::open_sqlite(dir).unwrap(),
            TenantId::default(),
        ));
        let saved = store.load().unwrap();
        let book = TaskBook::default();
        book.attach(store, saved);
        book
    }

    #[test]
    fn a_change_is_written_through_and_a_start_loads_it_back() {
        let dir = tempfile::tempdir().unwrap();
        {
            let book = kept(dir.path());
            book.observe_boot("d1", Some("boot-1"));
            begin(&book, "d1", "a", "d1:p", "w1");
            book.running("d1", &task("a"));
            begin(&book, "d1", "b", "d1:p", "w2");
            book.end("d1", &task("b"));
            book.flush();
        }
        let book = kept(dir.path());
        assert!(book.interrupted(None).is_empty());
        // The same boot id: nothing happened to the daemon; the running row is still running.
        assert_eq!(book.observe_boot("d1", Some("boot-1")), (vec![], vec![]));
        let (interrupted, _) = book.observe_boot("d1", Some("boot-2"));
        assert_eq!(
            interrupted.len(),
            1,
            "the running task, and not the ended one"
        );
        assert_eq!(interrupted[0].task, task("a"));
        drop(book);
        // The interruption was written too.
        assert_eq!(kept(dir.path()).interrupted(None).len(), 1);
    }

    #[test]
    fn a_forgotten_daemon_is_dropped_behind_the_changes_already_queued() {
        let dir = tempfile::tempdir().unwrap();
        let book = kept(dir.path());
        for n in 0..20 {
            begin(&book, "d1", &format!("t{n}"), "d1:p", "w");
            book.running("d1", &task(&format!("t{n}")));
        }
        book.observe_boot("d1", Some("boot-1"));
        book.forget_daemon("d1");
        book.flush();
        drop(book);
        let book = kept(dir.path());
        assert!(book.resend("d1").is_empty() && book.interrupted(None).is_empty());
        assert!(
            book.observe_restart("d1", Some("boot-1")).2,
            "no row and no boot id survive"
        );
    }

    #[test]
    fn a_first_seen_boot_id_is_a_restart_and_the_same_one_is_not() {
        let book = TaskBook::default();
        assert!(book.observe_restart("d1", Some("boot-1")).2);
        assert!(!book.observe_restart("d1", Some("boot-1")).2);
        assert!(book.observe_restart("d1", Some("boot-2")).2);
        assert!(
            !book.observe_restart("d1", None).2,
            "an older daemon announces none"
        );
    }
}
