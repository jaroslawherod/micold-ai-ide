//! The daemon as its container's init (#2763).
//!
//! Where the daemon is PID 1, every orphan in the container becomes its child: a hook or relay
//! helper whose CLI was killed stays a zombie until somebody waits for it. The daemon cannot wait
//! for "any child" itself, which would take the exit statuses its own spawns wait for, so it forks:
//! the parent stays PID 1 and only reaps and passes signals on, and the child is the daemon.

/// Makes a daemon that is not PID 1 behave as one, for tests: it adopts its orphans.
pub const AS_INIT_ENV: &str = "MICOLD_DAEMON_AS_INIT";

/// Become the init of the daemon where the daemon would be PID 1. Returns in the daemon; the init
/// process never returns. Call it before any thread exists.
#[cfg(unix)]
pub fn split_off_if_pid_one() {
    let asked = std::env::var_os(AS_INIT_ENV).is_some();
    if std::process::id() != 1 && !asked {
        return;
    }
    #[cfg(target_os = "linux")]
    if asked {
        std::env::remove_var(AS_INIT_ENV);
        // SAFETY: sets a flag of this process; no memory is involved.
        unsafe { libc::prctl(libc::PR_SET_CHILD_SUBREAPER, 1) };
    }
    // SAFETY: the signal sets are plain C structs, written before they are read. The process has one
    // thread here, so `fork` leaves the child with everything it had.
    unsafe {
        let mut waited: libc::sigset_t = std::mem::zeroed();
        let mut before: libc::sigset_t = std::mem::zeroed();
        libc::sigemptyset(&mut waited);
        for signal in [
            libc::SIGCHLD,
            libc::SIGTERM,
            libc::SIGINT,
            libc::SIGHUP,
            libc::SIGQUIT,
            libc::SIGUSR1,
            libc::SIGUSR2,
        ] {
            libc::sigaddset(&mut waited, signal);
        }
        libc::sigprocmask(libc::SIG_BLOCK, &waited, &mut before);
        match libc::fork() {
            // Could not fork: run as before, without reaping.
            -1 => {
                libc::sigprocmask(libc::SIG_SETMASK, &before, std::ptr::null_mut());
            }
            0 => {
                libc::sigprocmask(libc::SIG_SETMASK, &before, std::ptr::null_mut());
                // An init that is killed takes its daemon with it, as a namespace's PID 1 does.
                #[cfg(target_os = "linux")]
                libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL);
            }
            daemon => serve_as_init(&waited, daemon),
        }
    }
}

/// Reap whatever exits and pass every other signal to `daemon`, until it ends; then end with its
/// status.
#[cfg(unix)]
fn serve_as_init(waited: &libc::sigset_t, daemon: libc::pid_t) -> ! {
    loop {
        let mut signal = 0;
        // SAFETY: both pointers are to live values of the right type.
        if unsafe { libc::sigwait(waited, &mut signal) } != 0 {
            continue;
        }
        if signal != libc::SIGCHLD {
            // SAFETY: `kill` borrows no memory.
            unsafe { libc::kill(daemon, signal) };
            continue;
        }
        loop {
            let mut status = 0;
            // SAFETY: `status` is a live out-parameter.
            let pid = unsafe { libc::waitpid(-1, &mut status, libc::WNOHANG) };
            if pid <= 0 {
                break;
            }
            if pid == daemon {
                let code = if libc::WIFSIGNALED(status) {
                    128 + libc::WTERMSIG(status)
                } else {
                    libc::WEXITSTATUS(status)
                };
                std::process::exit(code);
            }
        }
    }
}

/// Only Unix has a PID 1 to be.
#[cfg(not(unix))]
pub fn split_off_if_pid_one() {}
