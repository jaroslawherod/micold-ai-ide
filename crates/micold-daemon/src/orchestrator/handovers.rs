//! Which tokens this orchestrator handed to which daemon for which task (#2126 M5b, FR-010): the
//! record that lets a replaced or removed token reach the work that holds it. It holds names and
//! ids, never a value. A hand-over lives until the task ends ([`Handovers::forget_task`], which
//! the caller runs when the order it made is over): a fixed lifetime would let a token replaced
//! or removed late miss a daemon still holding it. Only a clone, whose end the orchestrator is not
//! told of, is forgotten after [`KEEP`] ([`Handovers::record_until_clone_ends`]).

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use micold_core::work_order::TaskId;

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

/// The hand-overs in force, by daemon and task.
#[derive(Default)]
pub struct Handovers {
    notes: Mutex<HashMap<(String, TaskId), Note>>,
    /// The upstream credential names handed with each task's order (#2175 M16): names only.
    upstreams: Mutex<HashMap<(String, TaskId), Vec<String>>>,
}

impl Handovers {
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
        let mut notes = self.locked();
        notes.retain(|_, n| n.live());
        notes.insert(
            (daemon.to_owned(), task),
            Note {
                token_id: token_id.to_owned(),
                token_name: token_name.to_owned(),
                until,
            },
        );
    }

    /// Forget the hand-over for `task` on `daemon`: the work it was for is over.
    pub fn forget_task(&self, daemon: &str, task: &TaskId) {
        self.locked().remove(&(daemon.to_owned(), task.clone()));
        self.locked_upstreams()
            .remove(&(daemon.to_owned(), task.clone()));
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
        let mut notes = self.locked_upstreams();
        if names.is_empty() {
            notes.remove(&(daemon.to_owned(), task));
        } else {
            notes.insert((daemon.to_owned(), task), names);
        }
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
        let mut notes = self.locked_upstreams();
        for names in notes.values_mut() {
            names.retain(|n| n != name);
        }
        notes.retain(|_, names| !names.is_empty());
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
        self.locked().retain(|_, n| n.token_id != token_id);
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
}
