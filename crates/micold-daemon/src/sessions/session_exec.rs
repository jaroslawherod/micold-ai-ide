//! `micold-daemon session-exec [--stay] -- <command> [args]`: starts a session's process below a
//! child subreaper (#2816, research R7).
//!
//! A task's token socket answers only what descends from a session given that socket
//! ([`micold_core::access::socket_peers`]). A process that detaches (a double fork) would be handed to the
//! daemon or to PID 1 and be refused its own session's token, so the session's root adopts it.
//!
//! Who adopts must also collect. A shell does, so it becomes the subreaper itself: the attribute
//! survives `execve`. An AI CLI does not (Claude Code leaves every adopted child a zombie), so for
//! one the wrapper stays (`--stay`) as its parent and collects. The two share the process group,
//! which is what the daemon's teardown and the terminal's keys signal, so the wrapper passes
//! nothing on but the hang-up of the terminal, which only the session's leader is told.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

const STAY: &str = "--stay";

static WRAPPER: OnceLock<PathBuf> = OnceLock::new();

/// Start every session through the daemon binary `exe` from now on. The daemon says this once, at
/// its start; a process that does not (a test) starts them directly.
pub fn install(exe: PathBuf) {
    let _ = WRAPPER.set(exe);
}

/// Which process adopts what detaches from a session, and so has to collect it.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Reaper {
    /// The command itself, a shell.
    Command,
    /// The wrapper, which stays as the parent of an AI CLI.
    Wrapper,
}

/// What to put before `command` so it starts through the wrapper, or nothing: with none installed,
/// and for a command `path` does not have, whose spawn then fails with its own error.
pub(crate) fn prefix(
    command: &OsStr,
    path: Option<&OsStr>,
    cwd: Option<&Path>,
    reaper: Reaper,
) -> Option<Vec<OsString>> {
    let wrapper = WRAPPER.get().filter(|exe| exe.is_file())?;
    is_found(command, path, cwd.unwrap_or(Path::new("."))).then(|| {
        let mut prefix = vec![wrapper.clone().into_os_string(), "session-exec".into()];
        if reaper == Reaper::Wrapper {
            prefix.push(STAY.into());
        }
        prefix.push("--".into());
        prefix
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

/// The process entry: becomes `<command>`, or its parent; or says why not and returns 127.
pub fn main(args: &[OsString]) -> i32 {
    let stay = args.first().is_some_and(|first| first == STAY);
    let args = &args[usize::from(stay)..];
    let args = match args.split_first() {
        Some((first, rest)) if first == "--" => rest,
        _ => args,
    };
    let Some((command, rest)) = args.split_first() else {
        eprintln!("usage: micold-daemon session-exec [{STAY}] -- <command> [args]");
        return 2;
    };
    #[cfg(target_os = "linux")]
    {
        // SAFETY: sets a flag of this process; no memory is involved.
        unsafe { libc::prctl(libc::PR_SET_CHILD_SUBREAPER, 1) };
        if stay {
            // The daemon marks the process it started, which may be after the fork below.
            crate::platform::os::prefer_self_over_parent();
            stay_as_parent();
        }
    }
    use std::os::unix::process::CommandExt;
    let failed = std::process::Command::new(command).args(rest).exec();
    eprintln!("{}: {failed}", command.to_string_lossy());
    127
}

/// Returns in a child, which is to become the command. The parent collects every child it has or
/// adopts until that one ends, then ends as it did. Called while the process has one thread.
#[cfg(target_os = "linux")]
fn stay_as_parent() {
    // SAFETY: the signal sets are plain C structs, written before they are read. The process has
    // one thread, so `fork` leaves the child with everything it had.
    unsafe {
        let mut all: libc::sigset_t = std::mem::zeroed();
        let mut before: libc::sigset_t = std::mem::zeroed();
        libc::sigfillset(&mut all);
        libc::sigprocmask(libc::SIG_BLOCK, &all, &mut before);
        let parent = libc::getpid();
        match libc::fork() {
            // Could not fork: the command adopts what detaches, and leaves it uncollected.
            -1 => {}
            0 => {
                libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL);
                if libc::getppid() != parent {
                    libc::_exit(128 + libc::SIGKILL);
                }
            }
            command => collect_until_ended(command),
        }
        libc::sigprocmask(libc::SIG_SETMASK, &before, std::ptr::null_mut());
    }
}

#[cfg(target_os = "linux")]
fn collect_until_ended(command: libc::pid_t) -> ! {
    // The session's pipes and terminal are the command's: a copy here would keep them open.
    // SAFETY: closes or replaces this process's own descriptors.
    unsafe {
        let null = libc::open(c"/dev/null".as_ptr(), libc::O_RDWR);
        for fd in 0..3 {
            if null < 0 {
                libc::close(fd);
            } else {
                libc::dup2(null, fd);
            }
        }
    }
    // SAFETY: every pointer is to a live value of the right type.
    unsafe {
        let mut waited: libc::sigset_t = std::mem::zeroed();
        libc::sigemptyset(&mut waited);
        libc::sigaddset(&mut waited, libc::SIGCHLD);
        libc::sigaddset(&mut waited, libc::SIGHUP);
        loop {
            let mut info: libc::siginfo_t = std::mem::zeroed();
            let signal = libc::sigwaitinfo(&waited, &mut info);
            // The kernel tells a session's leader alone that its terminal hung up. A process that
            // signals the group has reached the command too.
            if signal == libc::SIGHUP && info.si_code == libc::SI_KERNEL {
                libc::kill(command, libc::SIGHUP);
            }
            let mut status = 0;
            loop {
                match libc::waitpid(-1, &mut status, libc::WNOHANG) {
                    pid if pid == command => end_as(status),
                    pid if pid > 0 => {}
                    _ => break,
                }
            }
        }
    }
}

/// End with the wait status `status`: the daemon reads this process's as the command's.
#[cfg(target_os = "linux")]
fn end_as(status: libc::c_int) -> ! {
    // SAFETY: changes only this process, which ends here.
    unsafe {
        if libc::WIFSIGNALED(status) {
            let signal = libc::WTERMSIG(status);
            let no_core = libc::rlimit {
                rlim_cur: 0,
                rlim_max: 0,
            };
            libc::setrlimit(libc::RLIMIT_CORE, &no_core);
            libc::signal(signal, libc::SIG_DFL);
            let mut only: libc::sigset_t = std::mem::zeroed();
            libc::sigemptyset(&mut only);
            libc::sigaddset(&mut only, signal);
            libc::raise(signal);
            libc::sigprocmask(libc::SIG_UNBLOCK, &only, std::ptr::null_mut());
            libc::_exit(128 + signal);
        }
        libc::_exit(libc::WEXITSTATUS(status));
    }
}
