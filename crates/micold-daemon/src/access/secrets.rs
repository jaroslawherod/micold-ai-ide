//! The tokens handed to this daemon's sessions, masked in what it keeps of them (#2816, FR-017;
//! research R10): the values, in memory only, and the masking of the files Claude Code writes, in
//! place, while the CLI goes on appending to them.

use std::collections::HashMap;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use micold_core::access::scoped_credential::SecretToken;
use micold_core::sessions::secret_mask::{HandedSecrets, SecretMask};

/// How much of a file is read at once.
const CHUNK: usize = 1 << 20;

/// What was handed over and what was already looked through.
#[derive(Default)]
pub struct Secrets {
    /// By the directory of the sessions it was handed to.
    handed: Mutex<HandedSecrets<PathBuf>>,
    /// The mask of everything handed over, and how often it changed.
    mask: Mutex<(u64, Arc<SecretMask>)>,
    /// How far each file was masked, and with which mask: a transcript only grows.
    done: Mutex<HashMap<PathBuf, (u64, u64)>>,
    /// The directories of sessions that were taken off the list and whose files are not masked yet.
    leaving: Mutex<Vec<PathBuf>>,
}

/// Keeps what was handed to the sessions of some directories until it is dropped: they are off the
/// list, and what their CLIs wrote has yet to be masked.
pub struct Leaving {
    secrets: Arc<Secrets>,
    cwds: Vec<PathBuf>,
}

impl Leaving {
    /// The sessions in `cwds` are about to be taken off the list.
    pub fn of(secrets: &Arc<Secrets>, cwds: Vec<PathBuf>) -> Self {
        locked(&secrets.leaving).extend(cwds.iter().cloned());
        Self {
            secrets: Arc::clone(secrets),
            cwds,
        }
    }
}

impl Drop for Leaving {
    fn drop(&mut self) {
        let mut leaving = locked(&self.secrets.leaving);
        for cwd in &self.cwds {
            if let Some(at) = leaving.iter().position(|one| one == cwd) {
                leaving.swap_remove(at);
            }
        }
    }
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Secrets {
    /// `value` was handed to the sessions in `cwd`.
    pub fn remember(&self, cwd: &Path, value: &SecretToken) {
        self.change(|handed| handed.remember(cwd.to_path_buf(), value));
    }

    /// Forget what was handed to the sessions of every directory that `listed` does not name and
    /// that no [`Leaving`] keeps.
    pub fn keep(&self, listed: impl Fn(&Path) -> bool) {
        let leaving = locked(&self.leaving).clone();
        self.change(|handed| handed.keep(|cwd| listed(cwd) || leaving.contains(cwd)));
    }

    fn change(&self, change: impl FnOnce(&mut HandedSecrets<PathBuf>)) {
        let mut handed = locked(&self.handed);
        change(&mut handed);
        let mut mask = locked(&self.mask);
        *mask = (mask.0 + 1, Arc::new(handed.mask()));
    }

    /// The mask of everything handed over.
    pub fn mask(&self) -> Arc<SecretMask> {
        Arc::clone(&locked(&self.mask).1)
    }

    /// Mask every file below `dir`, which is in the CLI's directory `config`. A link is not
    /// followed. **Blocking**.
    pub fn mask_below(&self, config: &Path, dir: &Path) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            match entry.file_type() {
                Ok(kind) if kind.is_dir() => self.mask_below(config, &entry.path()),
                Ok(kind) if kind.is_file() => self.mask_file(config, &entry.path()),
                _ => {}
            }
        }
    }

    /// Mask `file`, when it is a regular file inside the CLI's directory `config`: a session names
    /// some of these paths itself. **Blocking**.
    pub fn mask_file(&self, config: &Path, file: &Path) {
        let (version, mask) = locked(&self.mask).clone();
        let (Ok(config), Ok(real)) = (config.canonicalize(), file.canonicalize()) else {
            return;
        };
        if mask.is_empty() || !real.starts_with(&config) || !real.is_file() {
            return;
        }
        // One at a time: two passes over one file would only do the same work twice.
        let mut done = locked(&self.done);
        let from = match done.get(&real) {
            Some((until, with)) if *with == version => *until,
            _ => 0,
        };
        match mask_in_place(&real, from, &mask) {
            Ok(until) => {
                done.insert(real, (until, version));
            }
            Err(error) => {
                tracing::warn!(file = %real.display(), %error, "a session's file was not searched for tokens");
            }
        }
    }
}

/// Overwrite each value in `file` from byte `from` on with as many `*`; where the next pass starts,
/// before a value the file so far holds only the start of.
fn mask_in_place(file: &Path, from: u64, mask: &SecretMask) -> io::Result<u64> {
    let mut file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(file)?;
    let overlap = mask.longest().saturating_sub(1);
    let length = file.metadata()?.len();
    // A file written anew is searched from its start.
    let mut at = if from > length { 0 } else { from };
    let mut buffer = Vec::new();
    loop {
        buffer.clear();
        file.seek(SeekFrom::Start(at))?;
        let read = (&mut file)
            .take((CHUNK + overlap) as u64)
            .read_to_end(&mut buffer)?;
        for range in mask.find(&buffer) {
            file.seek(SeekFrom::Start(at + range.start as u64))?;
            file.write_all(&vec![b'*'; range.len()])?;
        }
        at += read.saturating_sub(overlap) as u64;
        if read < CHUNK + overlap {
            return Ok(at);
        }
    }
}
