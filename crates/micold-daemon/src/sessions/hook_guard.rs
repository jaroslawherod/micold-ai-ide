//! `micold-daemon hook-guard <file>`: runs an added hook of a project's workers for the CLI (#2996,
//! FR-024). The hook can block a tool call and ask the user, as any hook; what it says that would
//! allow one or change its input does not reach the CLI.

use std::ffi::{OsStr, OsString};
use std::io::Write;
use std::process::{Command, Stdio};

use micold_core::sessions::additions::guarded;

/// The exit code by which a hook says that it failed, which blocks nothing.
const FAILED: i32 = 1;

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

/// Run the script `file` with this process's input and errors, and say what of its answer may be
/// said. Its exit code stays: 2 is a block.
fn run(file: &OsStr) -> std::io::Result<i32> {
    let mut command = Command::new("/bin/sh");
    command.arg(file).stdin(Stdio::inherit());
    command.stderr(Stdio::inherit()).stdout(Stdio::piped());
    // What is written there is set in the session: the variables are settings of their own.
    command.env_remove("CLAUDE_ENV_FILE");
    ends_with_this_process(&mut command);
    let output = command.spawn()?.wait_with_output()?;
    let said = guarded(&String::from_utf8_lossy(&output.stdout));
    std::io::stdout().write_all(said.as_bytes())?;
    Ok(output.status.code().unwrap_or(FAILED))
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
