//! One record file per session on a daemon's own volume (#2309, FR-007, FR-009, FR-012,
//! research D4 and D5): `<data_dir>/sessions/<session-id>.json`, so a session comes back with its
//! model, effort, permission mode, main flag and unread mark after the daemon restarts, even one
//! that was never prompted (no conversation record yet).
//!
//! Only a daemon that keeps no `projects.json` (outside local mode, once it is stateless) writes
//! them. The catalog compares its sessions with what it last handed over ([`RecordSync`]) and the
//! differences go to a writer thread, so the disk is never touched under the state lock and one
//! session's write cannot delay another's prompt (Constitution II). A record holds ids, names,
//! paths and settings, never a secret (FR-012).

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::sync::Mutex;

use micold_core::sessions::session::Session;
use micold_core::workspaces::store::StoredSession;
use serde::{Deserialize, Serialize};

/// The directory of the records, under the daemon's data directory.
pub const DIR: &str = "sessions";
const SCHEMA_VERSION: u32 = 1;

#[derive(Serialize, Deserialize)]
struct Record {
    schema_version: u32,
    project: PathBuf,
    session: StoredSession,
}

enum Op {
    Save { id: uuid::Uuid, bytes: Vec<u8> },
    Remove(uuid::Uuid),
    RemoveProject(PathBuf),
    Flush(mpsc::SyncSender<()>),
}

fn file_name(id: uuid::Uuid) -> String {
    format!("{id}.json")
}

/// Whether `a` and `b` name one folder: equal, or the same once symlinks and `.` are resolved
/// (the catalog compares projects the same way, `Workspace` canonicalises on rename).
fn same_project(a: &Path, b: &Path) -> bool {
    a == b
        || match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
            (Ok(a), Ok(b)) => a == b,
            _ => false,
        }
}

/// The record store: reads synchronously, writes through a thread of its own.
pub struct SessionRecords {
    dir: PathBuf,
    tx: Mutex<mpsc::Sender<Op>>,
}

impl SessionRecords {
    /// Records under `data_dir/sessions`; starts the writer thread.
    pub fn at(data_dir: &Path) -> Self {
        let dir = data_dir.join(DIR);
        let (tx, rx) = mpsc::channel::<Op>();
        let writer_dir = dir.clone();
        std::thread::Builder::new()
            .name("session-records".into())
            .spawn(move || {
                for op in rx {
                    apply(&writer_dir, op);
                }
            })
            .expect("spawn the session record writer");
        Self {
            dir,
            tx: Mutex::new(tx),
        }
    }

    fn send(&self, op: Op) {
        let tx = self.tx.lock().unwrap_or_else(|e| e.into_inner());
        if tx.send(op).is_err() {
            tracing::warn!("the session record writer has stopped");
        }
    }

    /// Wait until every write queued so far is on disk.
    pub fn flush(&self) {
        let (done, wait) = mpsc::sync_channel(0);
        self.send(Op::Flush(done));
        let _ = wait.recv();
    }

    /// Every readable record of `project`, in file-name order. An unreadable file is moved to
    /// `<name>.bad` and logged, the others are used (FR-012). **Blocking.**
    pub fn load(&self, project: &Path) -> Vec<Session> {
        let Ok(entries) = std::fs::read_dir(&self.dir) else {
            return Vec::new();
        };
        let mut paths: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.extension().is_some_and(|e| e == "json")
                    && !p
                        .file_name()
                        .is_some_and(|n| n.to_string_lossy().starts_with('.'))
            })
            .collect();
        paths.sort();
        let mut found = Vec::new();
        for path in paths {
            match std::fs::read(&path)
                .map_err(|e| e.to_string())
                .and_then(|b| serde_json::from_slice::<Record>(&b).map_err(|e| e.to_string()))
            {
                Ok(record) if record.schema_version > SCHEMA_VERSION => {
                    // A newer build wrote it: left alone, so a rollback does not destroy it.
                    tracing::warn!(file = %path.display(), version = record.schema_version, "a session record is of a newer build; not restored");
                }
                Ok(record) if same_project(&record.project, project) => {
                    found.push(record.session.into_session());
                }
                Ok(_) => {}
                Err(err) => {
                    let bad = path.with_extension("json.bad");
                    tracing::warn!(file = %path.display(), %err, "a session record is unreadable; moved aside");
                    let _ = std::fs::rename(&path, bad);
                }
            }
        }
        found
    }

    /// Queue the removal of every record of `project`.
    pub fn remove_project(&self, project: &Path) {
        self.send(Op::RemoveProject(project.to_path_buf()));
    }
}

impl Drop for SessionRecords {
    /// What is queued reaches the disk before the store goes (#2309, FR-007): the process ending
    /// or the catalog being dropped never loses a write still in the queue.
    fn drop(&mut self) {
        self.flush();
    }
}

fn apply(dir: &Path, op: Op) {
    match op {
        Op::Save { id, bytes } => {
            if let Err(err) = micold_core::platform::owner_only::write(dir, &file_name(id), &bytes)
            {
                tracing::warn!(%err, session = %id, "could not write a session record");
            }
        }
        Op::Remove(id) => remove(dir, id),
        Op::RemoveProject(project) => {
            let Ok(entries) = std::fs::read_dir(dir) else {
                return;
            };
            for path in entries.flatten().map(|e| e.path()) {
                let mine = std::fs::read(&path)
                    .ok()
                    .and_then(|b| serde_json::from_slice::<Record>(&b).ok())
                    .is_some_and(|r| same_project(&r.project, &project));
                if mine {
                    let _ = std::fs::remove_file(path);
                }
            }
        }
        Op::Flush(done) => {
            let _ = done.send(());
        }
    }
}

fn remove(dir: &Path, id: uuid::Uuid) {
    match std::fs::remove_file(dir.join(file_name(id))) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(err) => tracing::warn!(%err, session = %id, "could not remove a session record"),
    }
}

/// What the catalog last handed to the writer, so only a change is queued again.
pub struct RecordSync {
    records: std::sync::Arc<SessionRecords>,
    last: Mutex<HashMap<uuid::Uuid, Vec<u8>>>,
}

impl RecordSync {
    pub fn new(records: std::sync::Arc<SessionRecords>) -> Self {
        Self {
            records,
            last: Mutex::default(),
        }
    }

    pub fn records(&self) -> &std::sync::Arc<SessionRecords> {
        &self.records
    }

    /// Note that `session` is already on disk as it is, so its first sync queues nothing and a
    /// later archive or removal of it still queues the removal. Called for each session a record
    /// restored.
    pub fn seed(&self, project: &Path, session: &Session) {
        let record = Record {
            schema_version: SCHEMA_VERSION,
            project: project.to_path_buf(),
            session: StoredSession::from_session(session),
        };
        if let Ok(bytes) = serde_json::to_vec_pretty(&record) {
            let mut last = self.last.lock().unwrap_or_else(|e| e.into_inner());
            last.insert(session.id.0, bytes);
        }
    }

    /// Queue what differs between `sessions` (each with its project) and the last call: a save
    /// for a new or changed session, a removal for one gone or archived (closed). Never blocks on
    /// the disk.
    pub fn sync<'a>(&self, sessions: impl Iterator<Item = (&'a Path, &'a Session)>) {
        let mut last = self.last.lock().unwrap_or_else(|e| e.into_inner());
        let mut live = std::collections::HashSet::new();
        for (project, session) in sessions {
            if session.archived {
                continue;
            }
            let id = session.id.0;
            live.insert(id);
            let record = Record {
                schema_version: SCHEMA_VERSION,
                project: project.to_path_buf(),
                session: StoredSession::from_session(session),
            };
            let Ok(bytes) = serde_json::to_vec_pretty(&record) else {
                continue;
            };
            if last.get(&id) != Some(&bytes) {
                last.insert(id, bytes.clone());
                self.records.send(Op::Save { id, bytes });
            }
        }
        last.retain(|id, _| {
            let keep = live.contains(id);
            if !keep {
                self.records.send(Op::Remove(*id));
            }
            keep
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use micold_core::sessions::session::{
        AiCli, PermissionMode, SessionId, SessionKind, SessionLabel, SessionLocation, TerminalMode,
    };
    use std::sync::Arc;

    fn session(n: u128) -> Session {
        let mut s = Session::restored_of_kind(
            SessionId::from_uuid(uuid::Uuid::from_u128(n)),
            SessionLocation::Default,
            SessionLabel::Pending,
            TerminalMode::AiCli,
            AiCli::ClaudeCode,
            SessionKind::Structured,
        );
        s.permission_mode = PermissionMode::Plan;
        s.unread = true;
        s.main = true;
        s
    }

    fn store(dir: &Path) -> (Arc<SessionRecords>, RecordSync) {
        let records = Arc::new(SessionRecords::at(dir));
        (Arc::clone(&records), RecordSync::new(records))
    }

    #[test]
    fn a_record_round_trips_its_fields_and_is_owner_only() {
        let data = tempfile::tempdir().unwrap();
        let (records, sync) = store(data.path());
        let s = session(1);
        sync.sync([(Path::new("/p"), &s)].into_iter());
        records.flush();
        let back = records.load(Path::new("/p"));
        assert_eq!(back.len(), 1);
        assert_eq!(back[0].id, s.id);
        assert_eq!(back[0].permission_mode, PermissionMode::Plan);
        assert!(back[0].unread && back[0].main);
        assert!(records.load(Path::new("/other")).is_empty());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let file = data.path().join(DIR).join(file_name(s.id.0));
            let mode = std::fs::metadata(file).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }
    }

    #[test]
    fn an_unchanged_session_is_not_written_again_and_a_gone_or_closed_one_is_removed() {
        let data = tempfile::tempdir().unwrap();
        let (records, sync) = store(data.path());
        let mut s = session(2);
        sync.sync([(Path::new("/p"), &s)].into_iter());
        records.flush();
        let file = data.path().join(DIR).join(file_name(s.id.0));
        std::fs::write(&file, "marker").unwrap();
        sync.sync([(Path::new("/p"), &s)].into_iter());
        records.flush();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "marker");
        s.archived = true;
        sync.sync([(Path::new("/p"), &s)].into_iter());
        records.flush();
        assert!(!file.exists(), "a closed session is not restored");
    }

    #[test]
    fn an_unreadable_record_is_moved_aside_and_the_others_are_used() {
        let data = tempfile::tempdir().unwrap();
        let (records, sync) = store(data.path());
        let s = session(3);
        sync.sync([(Path::new("/p"), &s)].into_iter());
        records.flush();
        let dir = data.path().join(DIR);
        std::fs::write(dir.join("broken.json"), "{ nope").unwrap();
        assert_eq!(records.load(Path::new("/p")).len(), 1);
        assert!(dir.join("broken.json.bad").exists());
        assert!(!dir.join("broken.json").exists());
    }

    #[test]
    fn a_record_of_an_older_build_with_fewer_fields_reads() {
        let data = tempfile::tempdir().unwrap();
        let (records, _sync) = store(data.path());
        let dir = data.path().join(DIR);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("old.json"),
            r#"{"schema_version":1,"project":"/p","session":{"id":"00000000-0000-0000-0000-000000000004"}}"#,
        )
        .unwrap();
        assert_eq!(records.load(Path::new("/p")).len(), 1);
    }

    #[test]
    fn a_record_whose_project_is_missing_on_disk_is_kept_by_load() {
        let data = tempfile::tempdir().unwrap();
        let (records, sync) = store(data.path());
        let s = session(5);
        sync.sync([(Path::new("/gone/project"), &s)].into_iter());
        records.flush();
        assert_eq!(records.load(Path::new("/gone/project")).len(), 1);
        assert_eq!(records.load(Path::new("/gone/project")).len(), 1);
    }

    #[test]
    fn removing_a_project_removes_its_records_only() {
        let data = tempfile::tempdir().unwrap();
        let (records, sync) = store(data.path());
        let (a, b) = (session(6), session(7));
        sync.sync([(Path::new("/a"), &a), (Path::new("/b"), &b)].into_iter());
        records.flush();
        records.remove_project(Path::new("/a"));
        records.flush();
        assert!(records.load(Path::new("/a")).is_empty());
        assert_eq!(records.load(Path::new("/b")).len(), 1);
    }

    #[test]
    fn a_record_holds_only_the_fields_of_a_session_and_no_token_value() {
        let data = tempfile::tempdir().unwrap();
        let (records, sync) = store(data.path());
        let mut s = session(8);
        s.label = SessionLabel::Named("ghp_0123456789abcdefghijklmnopqrstuvwxyz".into());
        sync.sync([(Path::new("/p"), &s)].into_iter());
        records.flush();
        let text = std::fs::read_to_string(data.path().join(DIR).join(file_name(s.id.0))).unwrap();
        let value: serde_json::Value = serde_json::from_str(&text).unwrap();
        let mut keys: Vec<String> = value["session"]
            .as_object()
            .unwrap()
            .keys()
            .cloned()
            .collect();
        keys.sort();
        // A field added to a record is a decision about secrets (FR-012): it is listed here.
        let known = [
            "id",
            "worktree_dir",
            "title",
            "label",
            "mode",
            "archived",
            "provider",
            "attention_seq",
            "unread",
            "origin",
            "origin_rejected",
            "agents",
            "main",
            "kind",
            "permission_mode",
            "auto_unavailable",
            "model",
            "effort",
            "conversation",
        ];
        for key in &keys {
            assert!(known.contains(&key.as_str()), "{key} is not a known field");
            assert!(!is_secret_word(key), "{key} looks like a secret field");
        }
    }

    fn is_secret_word(key: &str) -> bool {
        ["token", "secret", "password", "api_key", "credential"]
            .iter()
            .any(|w| key.to_lowercase().contains(w))
    }

    #[test]
    fn a_reader_never_sees_a_half_written_record() {
        let data = tempfile::tempdir().unwrap();
        let (records, sync) = store(data.path());
        let mut s = session(9);
        sync.sync([(Path::new("/p"), &s)].into_iter());
        records.flush();
        for i in 0..300 {
            s.label = SessionLabel::Named(format!("{i} {}", "x".repeat(4096)));
            sync.sync([(Path::new("/p"), &s)].into_iter());
            // The writer replaces the file while this reads it.
            assert_eq!(records.load(Path::new("/p")).len(), 1, "round {i}");
        }
        records.flush();
        let bad = std::fs::read_dir(data.path().join(DIR))
            .unwrap()
            .flatten()
            .any(|e| e.file_name().to_string_lossy().ends_with(".bad"));
        assert!(!bad, "a record was read half written and moved aside");
    }

    #[test]
    fn a_write_is_queued_without_waiting_for_the_disk() {
        // Principle II: the catalog syncs under the state lock, so a slow writer must not slow it.
        let data = tempfile::tempdir().unwrap();
        let (records, sync) = store(data.path());
        let (stall, release) = mpsc::sync_channel::<()>(0);
        // The writer blocks on this until it is released below.
        records.send(Op::Flush(stall));
        let s = session(10);
        let started = std::time::Instant::now();
        sync.sync([(Path::new("/p"), &s)].into_iter());
        assert!(started.elapsed() < std::time::Duration::from_secs(1));
        assert!(
            !data.path().join(DIR).join(file_name(s.id.0)).exists(),
            "the write waited for the stalled writer"
        );
        release.recv().unwrap();
        records.flush();
        assert!(data.path().join(DIR).join(file_name(s.id.0)).exists());
    }

    #[test]
    fn a_record_of_a_newer_build_is_not_restored_and_not_moved_aside() {
        let data = tempfile::tempdir().unwrap();
        let (records, _sync) = store(data.path());
        let dir = data.path().join(DIR);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("future.json"),
            r#"{"schema_version":99,"project":"/p","session":{"id":"00000000-0000-0000-0000-000000000011"}}"#,
        )
        .unwrap();
        assert!(records.load(Path::new("/p")).is_empty());
        assert!(dir.join("future.json").exists());
    }

    #[test]
    fn a_project_named_by_another_path_to_the_same_folder_is_found() {
        let data = tempfile::tempdir().unwrap();
        let repo = tempfile::tempdir().unwrap();
        let (records, sync) = store(data.path());
        let s = session(12);
        let dotted = repo.path().join(".");
        sync.sync([(dotted.as_path(), &s)].into_iter());
        records.flush();
        assert_eq!(records.load(repo.path()).len(), 1);
        records.remove_project(repo.path());
        records.flush();
        assert!(records.load(repo.path()).is_empty());
    }

    #[test]
    fn dropping_the_store_writes_what_is_queued() {
        let data = tempfile::tempdir().unwrap();
        let s = session(13);
        {
            let (_records, sync) = store(data.path());
            sync.sync([(Path::new("/p"), &s)].into_iter());
        }
        assert!(data.path().join(DIR).join(file_name(s.id.0)).exists());
    }

    #[test]
    fn a_seeded_session_is_not_written_again_but_is_removed_when_closed() {
        let data = tempfile::tempdir().unwrap();
        let (records, sync) = store(data.path());
        let mut s = session(14);
        sync.sync([(Path::new("/p"), &s)].into_iter());
        records.flush();
        let file = data.path().join(DIR).join(file_name(s.id.0));
        // A restart: a new sync knows nothing of what is on disk until it is told.
        let (records, sync) = store(data.path());
        sync.seed(Path::new("/p"), &s);
        std::fs::write(&file, "marker").unwrap();
        sync.sync([(Path::new("/p"), &s)].into_iter());
        records.flush();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "marker");
        s.archived = true;
        sync.sync([(Path::new("/p"), &s)].into_iter());
        records.flush();
        assert!(!file.exists(), "closed before any other change");
    }
}
