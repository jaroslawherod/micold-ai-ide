//! `micold-daemon session-exec -- <command> [args]`: starts a session's process as a child
//! subreaper (#2816, research R7).
//!
//! A task's token socket answers only what descends from a session given that socket
//! ([`micold_core::socket_peers`]). A process that detaches (a double fork) would be handed to the
//! daemon or to PID 1 and be refused its own session's token, so the session's root adopts it. The
//! attribute survives `execve` and the pid stays the same: the process group, the exit status and
//! the terminal are the command's own.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

static WRAPPER: OnceLock<PathBuf> = OnceLock::new();

/// Start every session through the daemon binary `exe` from now on. The daemon says this once, at
/// its start; a process that does not (a test) starts them directly.
pub fn install(exe: PathBuf) {
    let _ = WRAPPER.set(exe);
}

/// What to put before `command` so it starts through the wrapper, or nothing: with none installed,
/// and for a command `path` does not have, whose spawn then fails with its own error.
pub(crate) fn prefix(
    command: &OsStr,
    path: Option<&OsStr>,
    cwd: Option<&Path>,
) -> Option<[OsString; 3]> {
    let wrapper = WRAPPER.get().filter(|exe| exe.is_file())?;
    is_found(command, path, cwd.unwrap_or(Path::new("."))).then(|| {
        [
            wrapper.clone().into_os_string(),
            "session-exec".into(),
            "--".into(),
        ]
    })
}

fn is_found(command: &OsStr, path: Option<&OsStr>, cwd: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    let runs = |file: PathBuf| {
        std::fs::metadata(cwd.join(file))
            .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
    };
    if Path::new(command).components().count() > 1 {
        return runs(PathBuf::from(command));
    }
    path.is_some_and(|path| std::env::split_paths(path).any(|dir| runs(dir.join(command))))
}

/// The process entry: becomes `<command>`, or says why not and returns 127.
pub fn main(args: &[OsString]) -> i32 {
    use std::os::unix::process::CommandExt;
    let args = match args.split_first() {
        Some((first, rest)) if first == "--" => rest,
        _ => args,
    };
    let Some((command, rest)) = args.split_first() else {
        eprintln!("usage: micold-daemon session-exec -- <command> [args]");
        return 2;
    };
    #[cfg(target_os = "linux")]
    // SAFETY: sets a flag of this process; no memory is involved.
    unsafe {
        libc::prctl(libc::PR_SET_CHILD_SUBREAPER, 1);
    }
    let failed = std::process::Command::new(command).args(rest).exec();
    eprintln!("{}: {failed}", command.to_string_lossy());
    127
}
