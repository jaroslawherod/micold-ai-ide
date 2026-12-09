//! The fence that keeps a terminating process from overwriting what its replacement loaded
//! (#2309, FR-015, research D3): the process that is replaced (a deleted pod, a recreated
//! container) may still be writing for a moment, so the replacement reads no state until the old
//! one is gone. Two locks, taken in this order and held for the process's life:
//!
//! 1. an exclusive `std::fs::File` lock on a named file on the data volume, which the kernel
//!    releases when the holder dies;
//! 2. in PostgreSQL mode only, a session-level advisory lock on a dedicated connection, which the
//!    server releases when the connection dies. The database lives on its own volume, so two pods
//!    would lock two different files: this is the same fence on the shared state.
//!
//! The wait has no timeout of its own (the old process is killed by the grace period at most) and
//! logs every [`REPORT_EVERY`] naming what it waits for. The lock file holds nothing.

use std::fs::{File, OpenOptions, TryLockError};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::orchestrator::db::StoreHandle;

/// How often a wait says what it waits for.
pub const REPORT_EVERY: Duration = Duration::from_secs(10);
/// How often a wait looks again.
const POLL: Duration = Duration::from_millis(100);
/// The advisory lock's key: fixed, so every orchestrator on the database asks for the same one.
const ADVISORY_KEY: i64 = 0x6d69_636f_6c64_0001;

/// The locks of a running process; dropping it releases them.
pub struct DataLock {
    // Declared before the handle it was opened on, so it closes first.
    // In a mutex only so the lock is `Sync`: nothing else touches the connection.
    advisory: Option<std::sync::Mutex<sqlx::AnyConnection>>,
    _handle: Option<Arc<StoreHandle>>,
    _file: File,
    path: PathBuf,
}

impl DataLock {
    /// Take the exclusive lock on `path`, creating it (and its directory, owner-only) when
    /// missing, and wait while another process holds it. **Blocking**: call it from
    /// `spawn_blocking` in async code.
    pub fn acquire(path: &Path) -> io::Result<Self> {
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            create_dir_owner_only(parent)?;
        }
        let file = open_owner_only(path)?;
        let (start, mut reported) = (Instant::now(), Instant::now());
        loop {
            match file.try_lock() {
                Ok(()) => break,
                Err(TryLockError::WouldBlock) => {
                    if reported.elapsed() >= REPORT_EVERY {
                        reported = Instant::now();
                        tracing::info!(
                            lock = %path.display(),
                            waited_secs = start.elapsed().as_secs(),
                            "waiting for the previous process to release the data lock"
                        );
                    }
                    std::thread::sleep(POLL);
                }
                Err(TryLockError::Error(e)) => {
                    return Err(io::Error::new(
                        e.kind(),
                        format!("cannot lock {}: {e}", path.display()),
                    ))
                }
            }
        }
        Ok(Self {
            advisory: None,
            _handle: None,
            _file: file,
            path: path.to_path_buf(),
        })
    }

    /// The lock file this holds.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// In PostgreSQL mode: take the session advisory lock on a connection of `handle` that is
    /// kept open (never returned to the pool), waiting while another process holds it. A SQLite
    /// handle needs none: the file lock is its fence. **Blocking.**
    pub fn hold_postgres(&mut self, handle: &Arc<StoreHandle>) -> io::Result<()> {
        if !handle.is_postgres() {
            return Ok(());
        }
        let mut conn = handle
            .run(async { Ok(handle.pool().acquire().await?.detach()) })
            .map_err(io::Error::other)?;
        let (start, mut reported) = (Instant::now(), Instant::now());
        loop {
            let (got,): (bool,) = handle
                .run(async {
                    sqlx::query_as("SELECT pg_try_advisory_lock($1)")
                        .bind(ADVISORY_KEY)
                        .fetch_one(&mut conn)
                        .await
                })
                .map_err(io::Error::other)?;
            if got {
                break;
            }
            if reported.elapsed() >= REPORT_EVERY {
                reported = Instant::now();
                tracing::info!(
                    waited_secs = start.elapsed().as_secs(),
                    "waiting for the previous process to release the database lock"
                );
            }
            std::thread::sleep(POLL);
        }
        self.advisory = Some(std::sync::Mutex::new(conn));
        self._handle = Some(Arc::clone(handle));
        Ok(())
    }
}

#[cfg(unix)]
fn open_owner_only(path: &Path) -> io::Result<File> {
    use std::os::unix::fs::OpenOptionsExt as _;
    OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .mode(0o600)
        .open(path)
}

#[cfg(not(unix))]
fn open_owner_only(path: &Path) -> io::Result<File> {
    OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(path)
}

#[cfg(unix)]
fn create_dir_owner_only(dir: &Path) -> io::Result<()> {
    use std::os::unix::fs::DirBuilderExt as _;
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)
}

#[cfg(not(unix))]
fn create_dir_owner_only(dir: &Path) -> io::Result<()> {
    std::fs::create_dir_all(dir)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    #[test]
    fn a_second_holder_waits_for_the_first_and_then_sees_what_it_wrote() {
        let dir = tempfile::tempdir().unwrap();
        let lock = dir.path().join("orchestrator.lock");
        let data = dir.path().join("state");
        let first = DataLock::acquire(&lock).unwrap();
        let (got, second) = mpsc::channel();
        let waiter = std::thread::spawn({
            let (lock, data) = (lock.clone(), data.clone());
            move || {
                let _held = DataLock::acquire(&lock).unwrap();
                got.send(std::fs::read_to_string(&data).unwrap()).unwrap();
            }
        });
        assert!(
            second.recv_timeout(Duration::from_millis(400)).is_err(),
            "the second holder got the lock while the first held it"
        );
        // A late write of the first process, made before it lets go.
        std::fs::write(&data, "written by the first").unwrap();
        drop(first);
        assert_eq!(
            second.recv_timeout(Duration::from_secs(5)).unwrap(),
            "written by the first"
        );
        waiter.join().unwrap();
    }

    #[test]
    fn the_lock_file_is_empty_and_owner_only() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("deeper").join("orchestrator.lock");
        let held = DataLock::acquire(&path).unwrap();
        assert_eq!(held.path(), path);
        assert_eq!(std::fs::metadata(&path).unwrap().len(), 0);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            assert_eq!(
                std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
    }

    /// PostgreSQL mode: the second connection waits on the advisory lock until the first drops.
    /// Needs a database: `MICOLD_TEST_POSTGRES_URL`, like the other Postgres tests.
    #[test]
    #[cfg_attr(not(micold_postgres), ignore = "needs MICOLD_TEST_POSTGRES_URL")]
    fn postgres_mode_blocks_on_the_advisory_lock_until_the_first_connection_drops() {
        let url = std::env::var("MICOLD_TEST_POSTGRES_URL").expect("MICOLD_TEST_POSTGRES_URL");
        let dir = tempfile::tempdir().unwrap();
        let handle = StoreHandle::open_postgres(&url, None, 2).unwrap();
        let mut first = DataLock::acquire(&dir.path().join("a.lock")).unwrap();
        first.hold_postgres(&handle).unwrap();
        let (got, second) = mpsc::channel();
        let waiter = std::thread::spawn({
            let (handle, path) = (Arc::clone(&handle), dir.path().join("b.lock"));
            move || {
                let mut lock = DataLock::acquire(&path).unwrap();
                lock.hold_postgres(&handle).unwrap();
                got.send(()).unwrap();
            }
        });
        assert!(second.recv_timeout(Duration::from_millis(500)).is_err());
        drop(first);
        second.recv_timeout(Duration::from_secs(5)).unwrap();
        waiter.join().unwrap();
    }
}
