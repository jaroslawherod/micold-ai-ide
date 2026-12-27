//! `micold-daemon hook-guard <file>`: runs an added hook of a project's workers for the CLI (#2996,
//! FR-024). The hook can block a tool call and ask the user, as any hook; what it says that would
//! allow one or change its input does not reach the CLI. The hook is a script for a POSIX `sh`.

use std::ffi::{OsStr, OsString};
use std::io::{Read, Write};
use std::process::{Command, Stdio};
use std::sync::{mpsc, Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use micold_core::sessions::additions::guarded;

/// The exit code by which a hook says that it failed, which blocks nothing.
const FAILED: i32 = 1;

/// How long what the hook wrote is read after its end. All of it is in the pipes by then; only what
/// the hook left running keeps them open.
const REST: Duration = Duration::from_secs(1);

/// The binary's entry point for `hook-guard`; returns the process exit status.
pub fn main(args: &[OsString]) -> i32 {
    let [file] = args else {
        eprintln!("usage: micold-daemon hook-guard <file>");
        return FAILED;
    };
    match run(file) {
        Ok(code) => code,
        Err(error) => {
            eprintln!("the hook could not run: {error}");
            FAILED
        }
    }
}

/// Run the script `file` with this process's input, and say what of its answer may be said. Its exit
/// code stays: 2 is a block.
fn run(file: &OsStr) -> std::io::Result<i32> {
    // `sh` ends with 2 when it cannot read its script, which would be a block.
    if !std::fs::File::open(file)?.metadata()?.is_file() {
        return Err(std::io::Error::other("its script is no file"));
    }
    keep_others_out()?;
    let mut command = Command::new("sh");
    command.arg(file).stdin(Stdio::inherit());
    command.stderr(Stdio::piped()).stdout(Stdio::piped());
    // What is written there is set in the session: the variables are settings of their own.
    command.env_remove("CLAUDE_ENV_FILE");
    ends_with_this_process(&mut command);
    let mut child = command.spawn()?;
    let output = child.stdout.take().map(Taken::from);
    let errors = child.stderr.take().map(Taken::from);
    let status = child.wait()?;
    let until = Instant::now() + REST;
    let [output, errors] = [output, errors].map(|taken| taken.map_or(vec![], |t| t.until(until)));
    std::io::stderr().write_all(&errors)?;
    let said = guarded(&String::from_utf8_lossy(&output));
    std::io::stdout().write_all(said.as_bytes())?;
    Ok(status.code().unwrap_or(FAILED))
}

/// What a pipe gives, read beside the wait for the hook.
struct Taken {
    bytes: Arc<Mutex<Vec<u8>>>,
    ended: mpsc::Receiver<()>,
}

impl Taken {
    fn from(mut pipe: impl Read + Send + 'static) -> Self {
        let bytes = Arc::new(Mutex::new(vec![]));
        let (end, ended) = mpsc::channel::<()>();
        let into = Arc::clone(&bytes);
        std::thread::spawn(move || {
            // Dropped at the end of the pipe, which ends the wait of `until`.
            let _end = end;
            let mut part = [0; 8192];
            loop {
                match pipe.read(&mut part) {
                    Ok(0) => break,
                    Ok(len) => {
                        let mut into = into.lock().unwrap_or_else(PoisonError::into_inner);
                        into.extend_from_slice(&part[..len]);
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
                    Err(_) => break,
                }
            }
        });
        Self { bytes, ended }
    }

    /// All of it, or what came before `until`.
    fn until(self, until: Instant) -> Vec<u8> {
        let left = until.saturating_duration_since(Instant::now());
        let _ = self.ended.recv_timeout(left);
        std::mem::take(&mut *self.bytes.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

/// Keep the hook from this process's own output, which `/proc/$PPID/fd/1` would open for it: a
/// process of the same user has no way into one that is not dumpable, unless it is root. The daemon
/// of a worker runs as 65532.
fn keep_others_out() -> std::io::Result<()> {
    // SAFETY: `prctl` with this option takes a number and touches no memory of this process.
    #[cfg(target_os = "linux")]
    if unsafe { libc::prctl(libc::PR_SET_DUMPABLE, 0, 0, 0, 0) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

/// The CLI ends this process when the hook's time is over; the hook ends with it.
fn ends_with_this_process(command: &mut Command) {
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::process::CommandExt;
        // SAFETY: `prctl` is async-signal-safe and touches no memory of this process.
        unsafe {
            command.pre_exec(|| {
                libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL);
                Ok(())
            });
        }
    }
    #[cfg(not(target_os = "linux"))]
    let _ = command;
}
