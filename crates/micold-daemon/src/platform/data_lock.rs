//! The fence that keeps a terminating process from overwriting what its replacement loaded
//! (#2309, FR-015, research D3): the process that is replaced (a deleted pod, a recreated
//! container) may still be writing for a moment, so the replacement reads no state until the old
//! one is gone. The fence is an exclusive `std::fs::File` lock on a named file on the data volume, held
//! for the process's life; the kernel releases it when the holder dies.
//!
//! The wait has no timeout of its own (the old process is killed by the grace period at most) and
//! logs every [`REPORT_EVERY`] naming what it waits for. The lock file holds nothing.

use std::fs::{File, OpenOptions, TryLockError};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// How often a wait says what it waits for.
pub const REPORT_EVERY: Duration = Duration::from_secs(10);
/// How often a wait looks again.
pub const POLL: Duration = Duration::from_millis(100);

/// The lock of a running process; dropping it releases it.
pub struct DataLock {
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
            _file: file,
            path: path.to_path_buf(),
        })
    }

    /// The lock file this holds.
    pub fn path(&self) -> &Path {
        &self.path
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
}
