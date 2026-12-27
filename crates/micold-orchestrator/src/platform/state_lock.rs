//! The orchestrator's fence against the process it replaces (#2309, FR-015, research D3): the data
//! lock on its volume, then in PostgreSQL mode a session-level advisory lock on a dedicated
//! connection, which the server releases when the connection dies. The database lives on its own
//! volume, so two pods would lock two different files: this is the same fence on the shared state.

use std::io;
use std::sync::Arc;
use std::time::Instant;

use crate::platform::store::StoreHandle;
use micold_daemon::platform::data_lock::{DataLock, POLL, REPORT_EVERY};

/// The advisory lock's key: fixed, so every orchestrator on the database asks for the same one.
const ADVISORY_KEY: i64 = 0x6d69_636f_6c64_0001;

/// The locks of a running orchestrator; dropping it releases them.
pub struct StateLock {
    // Declared before the handle it was opened on, so it closes first.
    // In a mutex only so the lock is `Sync`: nothing else touches the connection.
    advisory: Option<std::sync::Mutex<sqlx::AnyConnection>>,
    _handle: Option<Arc<StoreHandle>>,
    _file: DataLock,
}

impl StateLock {
    /// The fence of a process that holds `file`.
    pub fn new(file: DataLock) -> Self {
        Self {
            advisory: None,
            _handle: None,
            _file: file,
        }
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;

    /// PostgreSQL mode: the second connection waits on the advisory lock until the first drops.
    /// Needs a database: `MICOLD_TEST_POSTGRES_URL`, like the other Postgres tests.
    #[test]
    #[cfg_attr(not(micold_postgres), ignore = "needs MICOLD_TEST_POSTGRES_URL")]
    fn postgres_mode_blocks_on_the_advisory_lock_until_the_first_connection_drops() {
        let url = std::env::var("MICOLD_TEST_POSTGRES_URL").expect("MICOLD_TEST_POSTGRES_URL");
        let dir = tempfile::tempdir().unwrap();
        let handle = StoreHandle::open_postgres(&url, None, 2).unwrap();
        let mut first = StateLock::new(DataLock::acquire(&dir.path().join("a.lock")).unwrap());
        first.hold_postgres(&handle).unwrap();
        let (got, second) = mpsc::channel();
        let waiter = std::thread::spawn({
            let (handle, path) = (Arc::clone(&handle), dir.path().join("b.lock"));
            move || {
                let mut lock = StateLock::new(DataLock::acquire(&path).unwrap());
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
