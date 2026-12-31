//! Unix process-tree teardown via the child's process group (plan W5, FR-036).

use std::io;
use std::os::unix::process::ExitStatusExt;

use portable_pty::{Child, ExitStatus};

/// `si_code` values `waitid` reports for a child that has terminated — `<sys/signal.h>` defines them
/// identically on Linux and macOS, but the `libc` crate carries them for Linux only.
const CLD_EXITED: libc::c_int = 1;
const CLD_KILLED: libc::c_int = 2;
const CLD_DUMPED: libc::c_int = 3;

/// The process tree rooted at a session's PTY child, reachable through its process **group**.
///
/// `portable-pty` makes each PTY child its own session / process-group leader (it `setsid`s and
/// adopts the slave as its controlling terminal), so the child's pgid equals its pid — a session
/// leader cannot move to another group — and every descendant that stayed in the group is reachable
/// through it. Nothing has to happen at spawn.
///
/// **A pid is only a name for the child until the child is reaped.** Up to then the kernel keeps it
/// reserved — for a zombie as much as for a running process — so no other process can have it, and
/// no other group can be numbered by it. After it, the pid can be handed to any new process, and a
/// teardown that still signalled through it would `SIGKILL` whatever group that stranger leads.
///
/// Two consequences:
///
/// - Noticing the child has exited must not reap it ([`Self::exit_status`]). A child that ends on
///   its own can leave descendants running, and the zombie's pid is the only way left to reach
///   them; reaping at the liveness check would leave them for good, where a Windows job ends them at
///   teardown. So the zombie is kept until teardown, which signals the group and then reaps.
/// - After the reap the pid is forgotten ([`Self::leader_reaped`]), and a teardown after that
///   signals nothing.
pub struct ProcessTree {
    pid: Option<u32>,
}

impl ProcessTree {
    /// Remember the child's pid; the group is reached through it at teardown.
    ///
    /// Also marks the child as the memory killer's first choice ([`prefer_for_oom_kill`]), so a
    /// session that runs out of memory loses its own process, not the daemon (FR-016).
    pub fn adopt(pid: u32) -> Self {
        prefer_for_oom_kill(pid);
        Self { pid: Some(pid) }
    }

    /// The child's exit status if it has exited, `None` while it runs — leaving an exited child
    /// **unreaped**, so its pid still names its group for [`Self::terminate`].
    ///
    /// `waitid(…, WNOWAIT)` reports the exit without collecting it; the eventual `wait` by the
    /// caller's teardown sees the same status. Once the child has been reaped there is no pid left,
    /// and the status comes from `child`, which caches what its own reap collected.
    pub fn exit_status(&self, child: &mut dyn Child) -> io::Result<Option<ExitStatus>> {
        let Some(pid) = self.pid else {
            return child.try_wait();
        };
        // SAFETY: `siginfo_t` is a plain C struct for which all-zero bytes are a valid value; it is
        // only an out-parameter here.
        let mut info: libc::siginfo_t = unsafe { std::mem::zeroed() };
        // SAFETY: `waitid` writes only into `info`, which lives for the whole call. `WNOHANG` makes
        // it return at once and `WNOWAIT` leaves the child waitable.
        let rc = unsafe {
            libc::waitid(
                libc::P_PID,
                pid as libc::id_t,
                &mut info,
                libc::WEXITED | libc::WNOHANG | libc::WNOWAIT,
            )
        };
        if rc == -1 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: `info` was filled by a successful `waitid` (or left zeroed when nothing had
        // changed, which `WNOHANG` reports as a zero `si_pid`), so the child-status fields are the
        // ones in use.
        let (reporter, status) = unsafe { (info.si_pid(), info.si_status()) };
        if reporter == 0 {
            return Ok(None);
        }
        // Re-encode as the `wait` status `std` decodes, so the result is exactly what reaping would
        // have returned.
        let raw = match info.si_code {
            CLD_EXITED => (status & 0xff) << 8,
            CLD_KILLED => status,
            CLD_DUMPED => status | 0x80,
            other => {
                return Err(io::Error::other(format!(
                    "waitid reported si_code {other} for an exited child"
                )));
            }
        };
        Ok(Some(std::process::ExitStatus::from_raw(raw).into()))
    }

    /// The child has been reaped: forget its pid before anything can reuse it.
    ///
    /// The caller must call this under the same lock as the reap, and call [`Self::terminate`] under
    /// it too — otherwise a reap can land between reading the pid and signalling it.
    pub fn leader_reaped(&mut self) {
        self.pid = None;
    }

    /// The pid [`Self::terminate`] would signal the group of, if any.
    #[cfg(test)]
    pub(crate) fn signal_target(&self) -> Option<u32> {
        self.pid
    }

    /// Signal the whole group: `kill(-pgid, SIGKILL)` ends the child *and* its descendants in one
    /// call — no orphaned helper processes when a session is closed or the daemon shuts down.
    ///
    /// The group is addressed by the pid directly rather than through `getpgid`: they are equal (see
    /// the type), and macOS does not answer `getpgid` for a zombie, which is exactly the child whose
    /// descendants still need reaching.
    ///
    /// Best-effort and idempotent: once the child is reaped there is no pid left to signal, and a
    /// group with nothing left in it just reports an error, ignored. `SIGKILL` matches the
    /// direct-child teardown (`Child::kill`) so a session close leaves nothing behind.
    pub fn terminate(&self) {
        let Some(pid) = self.pid else {
            return;
        };
        // SAFETY: `kill` with a negative pid signals the whole process group. It borrows no memory
        // and cannot corrupt process state; an error (group already empty) is intentionally ignored.
        unsafe {
            libc::kill(-(pid as libc::pid_t), libc::SIGKILL);
        }
    }
}

/// Completes when the process is asked to stop: `SIGTERM` (the service manager, `kill`, logout,
/// reboot), `SIGINT` or `SIGHUP` (a terminal closed under a foreground service). Pending until
/// then. A later signal changes nothing: the handlers stay installed, so none of them ends the
/// process by default while the unwind runs (stop-request contract §1).
///
/// The handlers are installed when this is **called**, not at the first poll, so a signal that
/// arrives before the accept loop starts is held for it rather than ending the process by its
/// default action. Call it inside the runtime.
pub fn stop_requested() -> impl std::future::Future<Output = ()> + Send {
    use tokio::signal::unix::{signal, SignalKind};
    let handlers = (
        signal(SignalKind::terminate()),
        signal(SignalKind::interrupt()),
        signal(SignalKind::hangup()),
    );
    async move {
        let (Ok(mut term), Ok(mut int), Ok(mut hup)) = handlers else {
            tracing::warn!(
                "could not listen for stop signals; only the idle stop will stop this service"
            );
            return std::future::pending().await;
        };
        tokio::select! {
            _ = term.recv() => {}
            _ = int.recv() => {}
            _ = hup.recv() => {}
        }
    }
}

/// How far above the daemon's own `oom_score_adj` a session's processes are put (#2775).
///
/// The kernel's OOM killer picks, inside the cgroup that ran out, the process with the highest
/// badness: its resident memory plus `oom_score_adj` thousandths of the cgroup's limit. A session and
/// the daemon share the cgroup (one container, one pod), so with equal adjustments the choice rests on
/// resident memory at the instant of the kill, and a runaway allocation caught early, beside a daemon
/// whose mapped binary and buffers are resident, can lose that comparison: the daemon is killed and
/// every session with it. 500 is half the limit: a session process with no memory of its own still
/// outranks a daemon using half the cgroup.
pub const SESSION_OOM_SCORE_ADJ_RAISE: i32 = 500;

/// Raise `pid`'s `oom_score_adj` to [`SESSION_OOM_SCORE_ADJ_RAISE`] above the daemon's own, capped
/// at the kernel's maximum of 1000. Its children inherit the value at fork, so the session's whole
/// tree is preferred. Raising needs no privilege; a failure (no `/proc`, a child already gone) is
/// logged and the session runs as before.
///
/// Linux only: other Unixes have no per-process OOM adjustment.
pub fn prefer_for_oom_kill(pid: u32) {
    #[cfg(target_os = "linux")]
    if let Err(error) = prefer_over("self", &pid.to_string()) {
        tracing::warn!(
            pid,
            %error,
            "could not raise the session's oom_score_adj; under memory pressure the daemon may \
             be killed in its place"
        );
    }
    #[cfg(not(target_os = "linux"))]
    let _ = pid;
}

#[cfg(target_os = "linux")]
fn prefer_over(daemon: &str, session: &str) -> io::Result<()> {
    let own = read_oom_score_adj(daemon).unwrap_or(0);
    let target = own.saturating_add(SESSION_OOM_SCORE_ADJ_RAISE).min(1000);
    std::fs::write(format!("/proc/{session}/oom_score_adj"), target.to_string())
}

/// [`prefer_for_oom_kill`] by the session's process itself, whose parent is the daemon. A failure
/// has nowhere to be logged: the terminal is the session's.
#[cfg(target_os = "linux")]
pub fn prefer_self_over_parent() {
    let parent = std::os::unix::process::parent_id().to_string();
    let _ = prefer_over(&parent, "self");
}

/// The `oom_score_adj` of `/proc/<who>`, `who` being a pid or `self`.
#[cfg(target_os = "linux")]
pub fn read_oom_score_adj(who: &str) -> Option<i32> {
    std::fs::read_to_string(format!("/proc/{who}/oom_score_adj"))
        .ok()?
        .trim()
        .parse()
        .ok()
}

#[cfg(all(test, target_os = "linux"))]
mod oom_tests {
    use super::*;

    /// #2775: a session's process is the OOM killer's first choice over the daemon. Before the
    /// fix the child kept the daemon's value, and the daemon was killed whenever the kernel picked the daemon instead of the runaway allocation.
    #[test]
    fn an_adopted_child_is_preferred_over_the_daemon_by_the_oom_killer() {
        let mut child = std::process::Command::new("sleep")
            .arg("5")
            .spawn()
            .unwrap();
        let _tree = ProcessTree::adopt(child.id());
        let own = read_oom_score_adj("self").unwrap();
        let theirs = read_oom_score_adj(&child.id().to_string()).unwrap();
        let _ = child.kill();
        let _ = child.wait();
        assert_eq!(theirs, (own + SESSION_OOM_SCORE_ADJ_RAISE).min(1000));
        // At 1000, the kernel's maximum (a worker pod, #3260), nothing can outrank the daemon.
        if own < 1000 {
            assert!(
                theirs > own,
                "the session ({theirs}) must outrank the daemon ({own})"
            );
        }
    }
}

#[cfg(test)]
mod stop_request_tests {
    use super::stop_requested;
    use std::time::Duration;

    /// U85, SR §1: the future is pending until the process receives `SIGTERM`, then completes;
    /// a second signal while it is completed changes nothing.
    #[tokio::test]
    async fn stop_requested_waits_for_sigterm_and_a_second_signal_changes_nothing() {
        let mut stop = Box::pin(stop_requested());
        assert!(
            tokio::time::timeout(Duration::from_millis(150), &mut stop)
                .await
                .is_err(),
            "completed with no signal"
        );
        // SAFETY: signals this process, which the future above has a handler for.
        unsafe { libc::kill(libc::getpid(), libc::SIGTERM) };
        tokio::time::timeout(Duration::from_secs(5), &mut stop)
            .await
            .expect("completes on SIGTERM");
        // SAFETY: as above; the handler stays installed after the future completed.
        unsafe { libc::kill(libc::getpid(), libc::SIGTERM) };
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}
