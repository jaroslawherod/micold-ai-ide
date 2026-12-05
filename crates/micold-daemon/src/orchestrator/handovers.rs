//! Which tokens this orchestrator handed to which daemon for which task (#2126 M5b, FR-010): the
//! record that lets a replaced or removed token reach the work that holds it. It holds names and
//! ids, never a value, and forgets a hand-over after [`KEEP`]: the daemon drops a task's token when
//! the task ends, and an old note only costs a message to a daemon that no longer holds it.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use micold_core::work_order::TaskId;

/// How long a hand-over is remembered.
pub const KEEP: Duration = Duration::from_secs(30 * 60);

struct Note {
    token_id: String,
    token_name: String,
    at: Instant,
}

/// The hand-overs in force, by daemon and task.
#[derive(Default)]
pub struct Handovers {
    notes: Mutex<HashMap<(String, TaskId), Note>>,
}

impl Handovers {
    fn locked(&self) -> std::sync::MutexGuard<'_, HashMap<(String, TaskId), Note>> {
        self.notes
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Note that token `token_id` (`token_name`) went to `daemon` for `task`.
    pub fn record(&self, daemon: &str, task: TaskId, token_id: &str, token_name: &str) {
        let mut notes = self.locked();
        notes.retain(|_, n| n.at.elapsed() < KEEP);
        notes.insert(
            (daemon.to_owned(), task),
            Note {
                token_id: token_id.to_owned(),
                token_name: token_name.to_owned(),
                at: Instant::now(),
            },
        );
    }

    /// Forget the hand-over for `task` on `daemon`: the work it was for is over.
    pub fn forget_task(&self, daemon: &str, task: &TaskId) {
        self.locked().remove(&(daemon.to_owned(), task.clone()));
    }

    /// The daemons holding token `token_id`: each with the token's name and its tasks there.
    pub fn holders(&self, token_id: &str) -> Vec<(String, String, Vec<TaskId>)> {
        let mut notes = self.locked();
        notes.retain(|_, n| n.at.elapsed() < KEEP);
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
