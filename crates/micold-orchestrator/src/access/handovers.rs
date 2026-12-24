//! Which tokens this orchestrator handed to which daemon for which task (#2126 M5b, FR-010): the
//! record that lets a replaced or removed token reach the work that holds it. It holds names and
//! ids, never a value. A hand-over lives until the task ends ([`Handovers::forget_task`], which
//! the caller runs when the order it made is over): a fixed lifetime would let a token replaced
//! or removed late miss a daemon still holding it. Only a clone, whose end the orchestrator is not
//! told of, is forgotten after [`KEEP`] ([`Handovers::record_until_clone_ends`]).
//!
//! With a SQL store ([`Handovers::attach`], #2309, migration 0014) every note of a task that ends
//! by being told writes through to it and is loaded at start, so a token replaced after an
//! orchestrator restart still reaches the task. A clone's note is not stored. A daemon's restart
//! does not forget its notes: Restart hands the current token again.

use std::collections::HashMap;
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

use micold_core::coordination::work_order::TaskId;

use crate::access::handovers_store::{SavedNote, SqlHandoverStore};

/// How long the hand-over of a clone is remembered.
pub const KEEP: Duration = Duration::from_secs(30 * 60);

struct Note {
    token_id: String,
    token_name: String,
    /// When the note is forgotten without its task ending; `None` for work whose end is told.
    until: Option<Instant>,
}

impl Note {
    fn live(&self) -> bool {
        self.until.is_none_or(|until| Instant::now() < until)
    }
}

/// One change on its way to the store.
enum Write {
    Put(SavedNote),
    Delete(String, TaskId),
    /// The daemon is forgotten: queued behind its earlier changes, so none lands after it.
    Forget(String),
    /// Answered once every change before it is written.
    Flush(mpsc::Sender<()>),
}

/// The thread that writes the changes in order: the store blocks on its own runtime, which the
/// async tasks that change the notes must not.
struct Writer {
    queue: mpsc::Sender<Write>,
    thread: std::thread::JoinHandle<()>,
}

impl Writer {
    fn start(store: Arc<SqlHandoverStore>) -> Self {
        let (queue, changes) = mpsc::channel::<Write>();
        let thread = std::thread::spawn(move || {
            for change in changes {
                let done = match change {
                    Write::Put(note) => store.put(&note),
                    Write::Delete(daemon, task) => store.delete(&daemon, &task),
                    Write::Forget(daemon) => store.forget_daemon(&daemon),
                    Write::Flush(answer) => {
                        let _ = answer.send(());
                        Ok(())
                    }
                };
                // Not fatal: the next change to that note writes it again.
                if let Err(error) = done {
                    tracing::warn!(%error, "a handover note was not saved");
                }
            }
        });
        Self { queue, thread }
    }
}

/// The hand-overs in force, by daemon and task.
#[derive(Default)]
pub struct Handovers {
    notes: Mutex<HashMap<(String, TaskId), Note>>,
    /// The upstream credential names handed with each task's order (#2175 M16): names only.
    upstreams: Mutex<HashMap<(String, TaskId), Vec<String>>>,
    writer: Mutex<Option<Writer>>,
}

impl Drop for Handovers {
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

impl Handovers {
    /// Keep the notes in `store` from now on, starting from what it saved (FR-010). Called once,
    /// at start, before any link is served; a second call changes nothing.
    pub fn attach(&self, store: Arc<SqlHandoverStore>, saved: Vec<SavedNote>) {
        let mut notes = self.locked();
        let mut upstreams = self.locked_upstreams();
        let mut writer = self
            .writer
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if writer.is_some() {
            return;
        }
        for saved in saved {
            let key = (saved.daemon, saved.task);
            if let Some((token_id, token_name)) = saved.token {
                notes.insert(
                    key.clone(),
                    Note {
                        token_id,
                        token_name,
                        until: None,
                    },
                );
            }
            if !saved.upstreams.is_empty() {
                upstreams.insert(key, saved.upstreams);
            }
        }
        *writer = Some(Writer::start(store));
    }

    /// Wait until every change made so far is written (tests, and a clean stop).
    pub fn flush(&self) {
        let (answer, done) = mpsc::channel();
        if self.write(Write::Flush(answer)) {
            let _ = done.recv();
        }
    }

    /// Queue `change` for the store; `false` when there is none.
    fn write(&self, change: Write) -> bool {
        self.writer
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .as_ref()
            .is_some_and(|writer| writer.queue.send(change).is_ok())
    }

    /// Write what is now held for `key`: its token (not a clone's) and upstream names, or delete
    /// the row when nothing is. Both maps are locked while queued, so the writes of one key go
    /// out in the order the changes were made.
    fn sync(&self, key: &(String, TaskId)) {
        let notes = self.locked();
        let upstreams = self.locked_upstreams();
        let token = notes
            .get(key)
            .filter(|n| n.until.is_none())
            .map(|n| (n.token_id.clone(), n.token_name.clone()));
        let names = upstreams.get(key).cloned().unwrap_or_default();
        let change = if token.is_none() && names.is_empty() {
            Write::Delete(key.0.clone(), key.1.clone())
        } else {
            Write::Put(SavedNote {
                daemon: key.0.clone(),
                task: key.1.clone(),
                token,
                upstreams: names,
            })
        };
        self.write(change);
    }

    /// Forget every note of `daemon`: the daemon is forgotten. Queued behind the changes already
    /// queued, so none lands after it.
    pub fn forget_daemon(&self, daemon: &str) {
        let mut notes = self.locked();
        let mut upstreams = self.locked_upstreams();
        notes.retain(|(d, _), _| d != daemon);
        upstreams.retain(|(d, _), _| d != daemon);
        self.write(Write::Forget(daemon.to_owned()));
    }

    fn locked(&self) -> std::sync::MutexGuard<'_, HashMap<(String, TaskId), Note>> {
        self.notes
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Note that token `token_id` (`token_name`) went to `daemon` for `task`, until the task ends.
    pub fn record(&self, daemon: &str, task: TaskId, token_id: &str, token_name: &str) {
        self.note(daemon, task, token_id, token_name, None);
    }

    /// [`Self::record`] for a clone, whose end the daemon does not report: forgotten after [`KEEP`].
    pub fn record_until_clone_ends(
        &self,
        daemon: &str,
        task: TaskId,
        token_id: &str,
        token_name: &str,
    ) {
        self.note(
            daemon,
            task,
            token_id,
            token_name,
            Some(Instant::now() + KEEP),
        );
    }

    fn note(
        &self,
        daemon: &str,
        task: TaskId,
        token_id: &str,
        token_name: &str,
        until: Option<Instant>,
    ) {
        let key = (daemon.to_owned(), task);
        {
            let mut notes = self.locked();
            notes.retain(|_, n| n.live());
            notes.insert(
                key.clone(),
                Note {
                    token_id: token_id.to_owned(),
                    token_name: token_name.to_owned(),
                    until,
                },
            );
        }
        self.sync(&key);
    }

    /// Forget the hand-over for `task` on `daemon`: the work it was for is over.
    pub fn forget_task(&self, daemon: &str, task: &TaskId) {
        let key = (daemon.to_owned(), task.clone());
        self.locked().remove(&key);
        self.locked_upstreams().remove(&key);
        self.sync(&key);
    }

    /// Forget the token handed to `task` on `daemon` and name it, when there was one.
    pub fn take_token(&self, daemon: &str, task: &TaskId) -> Option<String> {
        let key = (daemon.to_owned(), task.clone());
        let name = self.locked().remove(&key).map(|n| n.token_name);
        self.sync(&key);
        name
    }

    fn locked_upstreams(
        &self,
    ) -> std::sync::MutexGuard<'_, HashMap<(String, TaskId), Vec<String>>> {
        self.upstreams
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Note that the upstream credentials `names` went to `daemon` for `task`, until the task ends.
    pub fn record_upstreams(
        &self,
        daemon: &str,
        task: TaskId,
        names: impl IntoIterator<Item = String>,
    ) {
        let names: Vec<String> = names.into_iter().collect();
        let key = (daemon.to_owned(), task);
        {
            let mut notes = self.locked_upstreams();
            if names.is_empty() {
                notes.remove(&key);
            } else {
                notes.insert(key.clone(), names);
            }
        }
        self.sync(&key);
    }

    /// The daemons holding upstream credential `name`, each with its tasks there.
    pub fn upstream_holders(&self, name: &str) -> Vec<(String, Vec<TaskId>)> {
        let mut by_daemon: HashMap<String, Vec<TaskId>> = HashMap::new();
        for ((daemon, task), names) in self.locked_upstreams().iter() {
            if names.iter().any(|n| n == name) {
                by_daemon
                    .entry(daemon.clone())
                    .or_default()
                    .push(task.clone());
            }
        }
        let mut rows: Vec<_> = by_daemon.into_iter().collect();
        rows.sort();
        rows
    }

    /// Forget every hand-over of upstream credential `name` (it was removed).
    pub fn forget_upstream(&self, name: &str) {
        let changed: Vec<_> = {
            let mut notes = self.locked_upstreams();
            let changed = notes
                .iter()
                .filter(|(_, names)| names.iter().any(|n| n == name))
                .map(|(key, _)| key.clone())
                .collect();
            for names in notes.values_mut() {
                names.retain(|n| n != name);
            }
            notes.retain(|_, names| !names.is_empty());
            changed
        };
        for key in &changed {
            self.sync(key);
        }
    }

    /// The daemons holding token `token_id`: each with the token's name and its tasks there.
    pub fn holders(&self, token_id: &str) -> Vec<(String, String, Vec<TaskId>)> {
        let mut notes = self.locked();
        notes.retain(|_, n| n.live());
        let mut by_daemon: HashMap<String, (String, Vec<TaskId>)> = HashMap::new();
        for ((daemon, task), note) in notes.iter().filter(|(_, n)| n.token_id == token_id) {
            let entry = by_daemon
                .entry(daemon.clone())
                .or_insert_with(|| (note.token_name.clone(), Vec::new()));
            entry.1.push(task.clone());
        }
        let mut rows: Vec<_> = by_daemon
            .into_iter()
            .map(|(daemon, (name, tasks))| (daemon, name, tasks))
            .collect();
        rows.sort();
        rows
    }

    /// Forget every hand-over of token `token_id` (it was removed).
    pub fn forget_token(&self, token_id: &str) {
        let gone: Vec<_> = {
            let mut notes = self.locked();
            let gone = notes
                .iter()
                .filter(|(_, n)| n.token_id == token_id)
                .map(|(key, _)| key.clone())
                .collect();
            notes.retain(|_, n| n.token_id != token_id);
            gone
        };
        for key in &gone {
            self.sync(key);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// F3 (review A): a hand-over lasts until its task ends, a clone's until it is presumed over.
    #[test]
    fn a_hand_over_lasts_until_its_task_ends() {
        let book = Handovers::default();
        book.record("d1", TaskId::new("t1"), "tok-a", "a");
        book.note("d1", TaskId::new("t2"), "tok-a", "a", Some(Instant::now()));
        let holders = book.holders("tok-a");
        assert_eq!(
            holders[0].2,
            [TaskId::new("t1")],
            "the expired clone note is gone"
        );
        book.forget_task("d1", &TaskId::new("t1"));
        assert!(book.holders("tok-a").is_empty());
    }

    #[test]
    fn holders_are_grouped_by_daemon_and_forgotten_with_their_token() {
        let book = Handovers::default();
        book.record("d1", TaskId::new("t1"), "tok-a", "a");
        book.record("d1", TaskId::new("t2"), "tok-a", "a");
        book.record("d2", TaskId::new("t3"), "tok-b", "b");
        let holders = book.holders("tok-a");
        assert_eq!(holders.len(), 1);
        assert_eq!(holders[0].0, "d1");
        assert_eq!(holders[0].2.len(), 2);
        book.forget_token("tok-a");
        assert!(book.holders("tok-a").is_empty());
        assert_eq!(book.holders("tok-b").len(), 1);
    }

    fn kept(dir: &std::path::Path) -> (Handovers, Arc<SqlHandoverStore>) {
        let store = Arc::new(SqlHandoverStore::new(
            crate::platform::store::StoreHandle::open_sqlite(dir).unwrap(),
            micold_core::fleet::record::TenantId::default(),
        ));
        let book = Handovers::default();
        book.attach(Arc::clone(&store), store.load().unwrap());
        (book, store)
    }

    /// FR-010: a note survives a reopen, and is gone with its task, its token or its daemon.
    #[test]
    fn a_note_survives_a_reopen_and_is_removed_at_task_end_and_with_the_daemon() {
        let dir = tempfile::tempdir().unwrap();
        {
            let (book, _) = kept(dir.path());
            book.record("d1", TaskId::new("t1"), "tok-a", "a");
            book.record("d1", TaskId::new("t2"), "tok-a", "a");
            book.record("d2", TaskId::new("t3"), "tok-a", "a");
            book.record_upstreams("d1", TaskId::new("t1"), ["metrics".to_owned()]);
            book.record_until_clone_ends("d1", TaskId::new("clone"), "tok-a", "a");
            book.forget_task("d1", &TaskId::new("t2"));
        }
        let (book, store) = kept(dir.path());
        assert_eq!(
            book.holders("tok-a"),
            [
                ("d1".to_owned(), "a".to_owned(), vec![TaskId::new("t1")]),
                ("d2".to_owned(), "a".to_owned(), vec![TaskId::new("t3")]),
            ],
            "the ended task and the clone are not restored"
        );
        assert_eq!(
            book.upstream_holders("metrics"),
            [("d1".to_owned(), vec![TaskId::new("t1")])]
        );
        book.forget_daemon("d1");
        book.flush();
        assert_eq!(store.load().unwrap().len(), 1);
        book.forget_upstream("none");
        book.forget_token("tok-a");
        book.flush();
        assert!(store.load().unwrap().is_empty());
    }

    /// FR-010: a daemon restart interrupts the task book's row but keeps the note, so `holders`
    /// still names the task.
    #[test]
    fn a_daemon_restart_keeps_the_note_and_its_upstreams() {
        use crate::coordination::task_book::{TaskBook, TaskState};
        let dir = tempfile::tempdir().unwrap();
        let (book, _) = kept(dir.path());
        let tasks = TaskBook::default();
        tasks.observe_restart("d1", Some("boot-1"));
        let task = TaskId::new("t1");
        tasks.begin(
            "d1",
            &task,
            "d1:p",
            &micold_core::workspaces::project_identity::ProjectIdentity::new(
                "remote:github.com/a/b",
            )
            .unwrap(),
            std::path::Path::new("/srv/p"),
            "",
        );
        tasks.running("d1", &task);
        book.record("d1", task.clone(), "tok-a", "a");
        book.record_upstreams("d1", task.clone(), ["metrics".to_owned()]);
        let (interrupted, _, restarted) = tasks.observe_restart("d1", Some("boot-2"));
        assert!(restarted);
        assert_eq!(interrupted.len(), 1);
        assert_eq!(interrupted[0].state, TaskState::Interrupted);
        assert_eq!(book.holders("tok-a")[0].2, std::slice::from_ref(&task));
        assert_eq!(book.upstream_holders("metrics")[0].1, [task]);
    }
}
