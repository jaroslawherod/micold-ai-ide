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
//! Rows hold ids and names, never a token value. In memory only: a restarted orchestrator has no
//! earlier `boot_id` to compare, so it sees no change and keeps no stale row.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use micold_core::project_identity::ProjectIdentity;
use micold_core::work_order::TaskId;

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

/// See the module documentation.
#[derive(Default)]
pub struct TaskBook {
    inner: Mutex<Inner>,
}

impl TaskBook {
    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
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
        self.lock().rows.insert(
            key(daemon, task),
            TaskRow {
                daemon: daemon.to_owned(),
                task: task.clone(),
                project: project.to_owned(),
                identity: identity.clone(),
                path: path.to_path_buf(),
                dir: dir.to_owned(),
                state: TaskState::Pending,
                restarted: false,
            },
        );
    }

    /// The daemon answered the order and holds the task.
    pub fn running(&self, daemon: &str, task: &TaskId) {
        if let Some(row) = self.lock().rows.get_mut(&key(daemon, task)) {
            row.state = TaskState::Running;
        }
    }

    /// The task is over (or was refused): forget it.
    pub fn end(&self, daemon: &str, task: &TaskId) {
        self.lock().rows.remove(&key(daemon, task));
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
    /// to it again. The first boot seen counts, as the orchestrator may be the one that restarted.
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
        match previous {
            // Never seen since this orchestrator started: it may have restarted with the daemon
            // (the local stack going down and up), so the daemon is given its placed projects;
            // the book holds no task of an earlier boot to interrupt (#2299).
            None => return (Vec::new(), Vec::new(), true),
            Some(p) if p == boot_id => return (Vec::new(), Vec::new(), false),
            Some(_) => {}
        }
        let (mut interrupted, mut resend) = (Vec::new(), Vec::new());
        for row in inner.rows.values_mut().filter(|r| r.daemon == daemon) {
            match row.state {
                TaskState::Running => {
                    row.state = TaskState::Interrupted;
                    interrupted.push(row.clone());
                }
                TaskState::Pending => {
                    row.restarted = true;
                    resend.push(row.clone());
                }
                TaskState::Interrupted => {}
            }
        }
        (interrupted, resend, true)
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

    /// The user restarts an interrupted task: its row, now pending again; `None` when it is not
    /// interrupted (a second click, a task already restarted).
    pub fn restart(&self, daemon: &str, task: &TaskId) -> Option<TaskRow> {
        let mut inner = self.lock();
        let row = inner.rows.get_mut(&key(daemon, task))?;
        (row.state == TaskState::Interrupted).then(|| {
            row.state = TaskState::Pending;
            row.clone()
        })
    }

    /// Whether `task`'s pending order was cut by a restart of `daemon` and is to be sent again;
    /// true once per restart.
    pub fn take_resend(&self, daemon: &str, task: &TaskId) -> bool {
        self.lock()
            .rows
            .get_mut(&key(daemon, task))
            .is_some_and(|row| std::mem::take(&mut row.restarted))
    }

    /// A restart of `task` failed before the daemon held it: it is interrupted again, so the user
    /// can try once more.
    pub fn interrupted_again(&self, daemon: &str, task: &TaskId) {
        if let Some(row) = self.lock().rows.get_mut(&key(daemon, task)) {
            row.state = TaskState::Interrupted;
            row.restarted = false;
        }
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
}
