//! Daemon diagnostics (FR-043–047, task T025).
//!
//! The daemon is headless, so *where* it logs depends on how it was started. The sink is detected,
//! never assumed:
//!
//! | Context | Detection | Sink |
//! |---|---|---|
//! | systemd user unit | `JOURNAL_STREAM` names *our own* fd 2 | stderr, undecorated (journald adds its own metadata) |
//! | Foreground / dev | stderr `is_terminal()` | stderr, pretty + ANSI |
//! | Container | `MICOLD_LOG_STDERR` set | stderr, plain (the runtime collects it) |
//! | Auto-spawned (detached) | none of the above | rotating file under the user data dir |
//!
//! **Disk use is hard-capped** (FR-044): [`RotatingFile`] bounds each file *and* the number of files,
//! so total log size cannot exceed [`MAX_LOG_BYTES`] × ([`LOG_FILES`] + 1). `tracing-appender` was
//! rejected precisely because it cannot bound total disk.
//!
//! ## FR-047 — never log terminal content
//!
//! Terminal output and user input may contain source code, credentials and secrets. **No log event
//! may include PTY bytes, `SessionInput.bytes`, grid/scrollback content, or an OSC title.** Sessions
//! are referenced by identity and state only. `tests/log_redaction.rs` (T081) asserts this by driving
//! operations with a sentinel and grepping it against a captured in-memory log stream.

use std::fs::File;
use std::io;
use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use tracing_subscriber::filter::EnvFilter;
use tracing_subscriber::fmt;
use tracing_subscriber::fmt::writer::BoxMakeWriter;
use tracing_subscriber::prelude::*;

/// Maximum bytes per log file before rotation.
pub const MAX_LOG_BYTES: usize = 5 * 1024 * 1024;
/// Number of rotated files kept alongside the live one.
pub const LOG_FILES: usize = 2;
/// Environment variable controlling verbosity (standard `tracing` directives).
pub const LOG_ENV: &str = "MICOLD_LOG";
/// Set (to anything) to log to stderr even when it is not a terminal: containers, where the runtime
/// collects stderr and `kubectl logs` reads it (#2082).
pub const LOG_STDERR_ENV: &str = "MICOLD_LOG_STDERR";
/// Where the process logs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogSink {
    /// Standard error.
    Stderr,
    /// The systemd journal, through standard error.
    Journald,
    /// The rotating file.
    File,
}

/// What logging was initialised to.
#[derive(Debug, Clone)]
pub struct Logging {
    /// Which sink is active.
    pub sink: LogSink,
    /// The log file path, when logging to a file.
    pub path: Option<PathBuf>,
}

/// A cloneable handle to the rotating writer, so it can be used as a `MakeWriter`.
#[derive(Clone)]
struct RotateHandle(Arc<Mutex<RotatingFile>>);

impl io::Write for RotateHandle {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.lock().expect("log writer poisoned").write(buf)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.0.lock().expect("log writer poisoned").flush()
    }
}

/// Is *our own* stderr the journal stream systemd named in `JOURNAL_STREAM`?
///
/// The variable's **presence** does not answer that, and reading it as though it did is what left
/// the auto-spawned daemon with no log at all (BUG-015). `JOURNAL_STREAM` is inherited: it survives
/// every fork/exec down the tree, including into a child whose stderr the parent has redirected
/// somewhere else entirely — which is exactly the graphical-session case, where the client is started by the
/// graphical session and points the daemon's stderr at `/dev/null`. Presence therefore means "some
/// ancestor's stderr went to the journal", and choosing journald on it means discarding every line.
///
/// systemd specifies the check instead of the detection: the value is `device:inode` of the stream,
/// and `sd_journal_stream_fd(3)` says applications "may check whether their standard output or
/// standard error output match this value". So compare it against `fstat(2)` of the descriptor in
/// hand, which is what distinguishes the two cases.
///
/// Linux-only because systemd is. Everywhere else there is no journal to be, and this is `false`.
#[cfg(target_os = "linux")]
fn stderr_is_journal_stream() -> bool {
    use std::os::fd::AsRawFd;
    std::env::var_os("JOURNAL_STREAM")
        .is_some_and(|value| names_this_stream(&value, io::stderr().as_raw_fd()))
}

#[cfg(not(target_os = "linux"))]
fn stderr_is_journal_stream() -> bool {
    false
}

/// Does `value` — a `JOURNAL_STREAM` value, `device:inode` in decimal — name the stream `fd` is
/// open on? A value we cannot parse is not a match; the fallback is a log we can read.
#[cfg(target_os = "linux")]
fn names_this_stream(value: &std::ffi::OsStr, fd: std::os::fd::RawFd) -> bool {
    let Some((dev, ino)) = value.to_str().and_then(|s| s.split_once(':')) else {
        return false;
    };
    let (Ok(dev), Ok(ino)) = (dev.parse::<u64>(), ino.parse::<u64>()) else {
        return false;
    };
    let mut stat = std::mem::MaybeUninit::<libc::stat>::uninit();
    // SAFETY: `fstat` writes a `struct stat` through the pointer we own and touches nothing else.
    // `fd` is only read for the duration of the call, and a bad one is reported as -1, not UB.
    if unsafe { libc::fstat(fd, stat.as_mut_ptr()) } != 0 {
        return false;
    }
    // SAFETY: `fstat` returned 0, so it initialised the struct.
    let stat = unsafe { stat.assume_init() };
    stat.st_dev == dev && stat.st_ino == ino
}

/// The conventional log file location, beside the other per-user daemon state.
///
/// `data_local_dir`, not `data_dir`, and the difference only shows on Windows, where the latter is
/// the **roaming** profile: R2.3 requires that logs never sync to a roaming profile, and until
/// 2026-08-27 they did (BUG-015). On Linux and macOS the two are the same directory, which is what
/// makes this a one-word fix rather than a move — and the directory has to stay put, because the
/// sandbox (feature 027) mounts it into the container as the daemon's whole state directory. That
/// mount is why the log is here and not under `state_dir()` as R2.3 first specified; R2.3 now
/// records the implemented location.
pub fn default_log_path() -> Option<PathBuf> {
    micold_core::platform::paths::data_local_dir().map(|dir| dir.join("micold-daemon.log"))
}

/// Appends `line` to the default log file, creating it and its folder. Best effort: a process that
/// cannot write its log has nowhere better to report that. Used before the subscriber exists (a
/// fatal start, the start script's output).
pub fn append_line(line: &str) {
    use std::io::Write;
    let Some(path) = default_log_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
    {
        let _ = writeln!(file, "{line}");
    }
}

fn base_filter() -> EnvFilter {
    crate::platform::settings::current()
        .log
        .as_deref()
        .and_then(|directives| EnvFilter::try_new(directives).ok())
        .unwrap_or_else(|| EnvFilter::new("info"))
}

/// Log to stderr? `Some(ansi)` when it is a terminal (pretty) or [`LOG_STDERR_ENV`] forces it
/// (plain: a container runtime collects it), else `None`.
fn stderr_sink(terminal: bool, forced: bool) -> Option<bool> {
    (terminal || forced).then_some(terminal)
}

/// Initialise tracing for this process. Idempotent per process (a second call is an error from
/// `tracing`, which is returned rather than panicking).
pub fn init() -> io::Result<Logging> {
    // Pick the sink; one subscriber install below serves all four cases. systemd sets
    // JOURNAL_STREAM on units whose stdout/stderr go to the journal; the journal supplies
    // timestamps and metadata, so ours would be redundant noise.
    let journald = stderr_is_journal_stream();
    let mut path = None;
    let (sink, ansi, writer) = if journald {
        (LogSink::Journald, false, BoxMakeWriter::new(io::stderr))
    } else if let Some(ansi) = stderr_sink(
        io::stderr().is_terminal(),
        std::env::var_os(LOG_STDERR_ENV).is_some(),
    ) {
        (LogSink::Stderr, ansi, BoxMakeWriter::new(io::stderr))
    } else if let Some(file) = default_log_path() {
        // Detached (the auto-spawn case): nobody is reading stderr, so log to a size-capped file.
        if let Some(parent) = file.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let rotating = RotatingFile::open(&file, LOG_FILES, MAX_LOG_BYTES)?;
        let handle = RotateHandle(Arc::new(Mutex::new(rotating)));
        path = Some(file);
        (
            LogSink::File,
            false,
            BoxMakeWriter::new(move || handle.clone()),
        )
    } else {
        // No data dir: fall back to stderr rather than losing diagnostics entirely.
        (LogSink::Stderr, false, BoxMakeWriter::new(io::stderr))
    };
    let layer = fmt::layer().with_ansi(ansi).with_writer(writer);
    let layer = if journald {
        layer.without_time().boxed()
    } else {
        layer.boxed()
    };
    tracing_subscriber::registry()
        .with(base_filter())
        .with(layer)
        .try_init()
        .map_err(io::Error::other)?;
    Ok(Logging { sink, path })
}

/// A log file that rotates by size: `path` is the live file, `path.1` the previous one, up to
/// `path.<keep>`; the oldest falls off. Bounds each file AND the file count, so total disk use is
/// capped (FR-044). A write never splits: it rotates first when it would push a non-empty live file
/// past `limit`, so a file exceeds `limit` only by a single write larger than `limit` on its own.
struct RotatingFile {
    path: PathBuf,
    keep: usize,
    limit: usize,
    /// `None` only inside `rotate`, so the live file is closed before it is renamed (Windows).
    file: Option<File>,
    written: usize,
}

impl RotatingFile {
    /// Open (or continue) the live file at `path`, counting what it already holds toward `limit`.
    fn open(path: &Path, keep: usize, limit: usize) -> io::Result<Self> {
        let file = open_log(path)?;
        let written = usize::try_from(file.metadata()?.len()).unwrap_or(usize::MAX);
        Ok(Self {
            path: path.to_path_buf(),
            keep,
            limit,
            file: Some(file),
            written,
        })
    }

    fn numbered(&self, n: usize) -> PathBuf {
        let mut name = self.path.clone().into_os_string();
        name.push(format!(".{n}"));
        PathBuf::from(name)
    }

    /// Shift `path.<n>` to `path.<n+1>` from the oldest down, drop the one past `keep`, and start
    /// an empty live file.
    fn rotate(&mut self) -> io::Result<()> {
        if let Some(mut file) = self.file.take() {
            io::Write::flush(&mut file)?;
        }
        if self.keep == 0 {
            std::fs::remove_file(&self.path)?;
        } else {
            match std::fs::remove_file(self.numbered(self.keep)) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
                _ => {}
            }
            for n in (1..self.keep).rev() {
                match std::fs::rename(self.numbered(n), self.numbered(n + 1)) {
                    Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
                    _ => {}
                }
            }
            std::fs::rename(&self.path, self.numbered(1))?;
        }
        self.file = Some(open_log(&self.path)?);
        self.written = 0;
        Ok(())
    }
}

impl io::Write for RotatingFile {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.written > 0 && self.written.saturating_add(buf.len()) > self.limit {
            self.rotate()?;
        }
        // A rotate that failed part-way left no live file: reopen it rather than lose the log.
        let file = match &mut self.file {
            Some(file) => file,
            None => self.file.insert(open_log(&self.path)?),
        };
        let n = io::Write::write(file, buf)?;
        self.written += n;
        Ok(n)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.file.as_mut().map_or(Ok(()), io::Write::flush)
    }
}

/// Open the live log for appending. Logs may name projects and worktrees, so the file is
/// owner-only on Unix.
fn open_log(path: &Path) -> io::Result<File> {
    let mut opts = std::fs::OpenOptions::new();
    opts.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    opts.open(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(target_os = "linux")]
    use std::os::unix::fs::MetadataExt;

    #[cfg(target_os = "linux")]
    #[test]
    fn an_inherited_journal_stream_is_not_our_own() {
        use std::os::fd::AsRawFd;
        // A real stream, named the way systemd names one, that simply is not the one we hold. This
        // is the graphical-session case in miniature: the variable came down the tree, our fd 2 did not.
        let dir = tempfile::tempdir().unwrap();
        let other = dir.path().join("someone-elses-stream");
        std::fs::write(&other, b"").unwrap();
        let meta = std::fs::metadata(&other).unwrap();
        let value = std::ffi::OsString::from(format!("{}:{}", meta.dev(), meta.ino()));
        assert!(!names_this_stream(&value, io::stderr().as_raw_fd()));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn the_stream_we_are_actually_holding_is_recognised() {
        use std::os::fd::AsRawFd;
        // The half a blanket `false` would also satisfy. Under a systemd user unit fd 2 *is* the
        // named stream, and answering "no" there would double every line into a file nobody reads.
        let fd = io::stderr().as_raw_fd();
        let mut stat = std::mem::MaybeUninit::<libc::stat>::uninit();
        // SAFETY: same contract as `names_this_stream`'s own call.
        assert_eq!(unsafe { libc::fstat(fd, stat.as_mut_ptr()) }, 0);
        // SAFETY: `fstat` returned 0.
        let stat = unsafe { stat.assume_init() };
        let value = std::ffi::OsString::from(format!("{}:{}", stat.st_dev, stat.st_ino));
        assert!(names_this_stream(&value, fd));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn the_device_half_of_the_comparison_is_not_optional() {
        use std::os::fd::AsRawFd;
        // Our own inode number, on a device that is not ours. Inode numbers are only unique within a
        // filesystem, so comparing the inode alone would call this a match — and a probe that
        // dropped `st_dev` passed every other gate in this file.
        let fd = io::stderr().as_raw_fd();
        let mut stat = std::mem::MaybeUninit::<libc::stat>::uninit();
        // SAFETY: same contract as `names_this_stream`'s own call.
        assert_eq!(unsafe { libc::fstat(fd, stat.as_mut_ptr()) }, 0);
        // SAFETY: `fstat` returned 0.
        let stat = unsafe { stat.assume_init() };
        let value = std::ffi::OsString::from(format!("{}:{}", stat.st_dev + 1, stat.st_ino));
        assert!(
            !names_this_stream(&value, fd),
            "the device must be compared too"
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_value_we_cannot_read_is_not_a_match() {
        use std::os::fd::AsRawFd;
        // Not a match, rather than an error or a panic: the fallback is a log we can read, so an
        // unparseable value costs nothing, and systemd is free to change the format.
        let fd = io::stderr().as_raw_fd();
        for bad in ["", "8", "8:", ":12", "eight:twelve", "8:12:16"] {
            let value = std::ffi::OsString::from(bad);
            assert!(!names_this_stream(&value, fd), "{bad:?} must not match");
        }
    }

    #[test]
    fn total_disk_use_is_hard_capped() {
        // FR-044: the cap is a property of the configuration, not of operator discipline.
        let max_total = MAX_LOG_BYTES * (LOG_FILES + 1);
        assert!(max_total <= 16 * 1024 * 1024, "log cap must stay bounded");
    }

    #[test]
    fn rotation_bounds_the_file_count_on_disk() {
        use std::io::Write;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.log");
        // A tiny limit so a few writes force several rotations.
        let mut rotate = RotatingFile::open(&path, 2, 64).unwrap();
        // One write per line, as the fmt layer writes one formatted event at a time.
        for i in 0..200 {
            let line = format!("line {i} with some padding to force rotation\n");
            rotate.write_all(line.as_bytes()).unwrap();
        }
        rotate.flush().unwrap();

        let mut names: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        assert_eq!(
            names,
            ["test.log", "test.log.1", "test.log.2"],
            "rotation must keep the live file + 2"
        );
        for name in &names {
            let len = std::fs::metadata(dir.path().join(name)).unwrap().len();
            assert!(len <= 64, "{name} is {len} bytes, past the 64-byte limit");
        }
        let newest = std::fs::read_to_string(&path).unwrap();
        assert!(newest.ends_with("line 199 with some padding to force rotation\n"));
        let previous = std::fs::read_to_string(dir.path().join("test.log.1")).unwrap();
        assert!(
            previous.contains("line 198 "),
            "the previous file holds the line before"
        );
    }

    #[test]
    fn reopening_continues_the_live_file_toward_its_limit() {
        use std::io::Write;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.log");
        std::fs::write(&path, [b'x'; 60]).unwrap();
        // 60 bytes are already there, so the next 10-byte write starts a new file.
        let mut rotate = RotatingFile::open(&path, 2, 64).unwrap();
        rotate.write_all(&[b'y'; 10]).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), [b'y'; 10]);
        assert_eq!(
            std::fs::read(dir.path().join("test.log.1")).unwrap(),
            [b'x'; 60]
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_rotated_in_log_file_is_owner_only() {
        use std::io::Write;
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.log");
        let mut rotate = RotatingFile::open(&path, 1, 8).unwrap();
        rotate.write_all(b"12345678").unwrap();
        rotate.write_all(b"9").unwrap();
        let mode = std::fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    #[test]
    fn stderr_sink_is_forced_plain_in_a_container_and_pretty_on_a_terminal() {
        assert_eq!(stderr_sink(false, true), Some(false));
        assert_eq!(stderr_sink(true, false), Some(true));
        assert_eq!(stderr_sink(true, true), Some(true));
        assert_eq!(stderr_sink(false, false), None);
    }
}
