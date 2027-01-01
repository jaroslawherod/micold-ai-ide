//! Which processes may ask a task's token socket (#2816, FR-003, research R7).
//!
//! Every session of a daemon runs as one user, so a socket's file mode does not keep one session
//! from another's. The daemon therefore registers the processes it starts with a task's socket: a
//! session's root process, and its own git children. A peer is answered when the nearest
//! registered process among itself and its ancestors was given that socket. A session's root is a
//! child subreaper (`session-exec`), so a process that detached is still below it.
//!
//! A process of the same user can still read another's memory or environment: this keeps the
//! socket from answering it, no more.

use std::io;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::{PoisonError, RwLock};

/// The environment variable naming the socket a process was given (not secret).
pub const SOCKET_ENV: &str = "MICOLD_TASK_SOCK";

struct Peer {
    pid: u32,
    /// When the process started, so a pid used again is not taken for it.
    started: u64,
    sock: PathBuf,
}

/// Read-locked across a spawn and its registration, write-locked by a check: a process that asks
/// at once finds itself registered.
static SPAWNING: RwLock<()> = RwLock::new(());
static PEERS: RwLock<Vec<Peer>> = RwLock::new(Vec::new());

/// A process's parent and start time, from `/proc/<pid>/stat`. `None` when it is gone.
pub(crate) fn stat(pid: u32) -> Option<(u32, u64)> {
    let text = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    // The command's name is in parentheses and may hold anything, a parenthesis too.
    let fields: Vec<&str> = text.rsplit_once(')')?.1.split_whitespace().collect();
    Some((fields.get(1)?.parse().ok()?, fields.get(19)?.parse().ok()?))
}

/// The process `pid`, and what descends from it, may ask `sock`.
pub fn register(pid: u32, sock: &Path) {
    let Some((_, started)) = stat(pid) else {
        return;
    };
    let mut peers = PEERS.write().unwrap_or_else(PoisonError::into_inner);
    peers.retain(|p| stat(p.pid).is_some_and(|(_, at)| at == p.started));
    peers.push(Peer {
        pid,
        started,
        sock: sock.to_path_buf(),
    });
}

/// Runs `spawn` and registers the process it made, whose id `pid` gives, for `sock`.
pub fn spawn_with<T, E>(
    sock: Option<&Path>,
    spawn: impl FnOnce() -> Result<T, E>,
    pid: impl FnOnce(&T) -> Option<u32>,
) -> Result<T, E> {
    let Some(sock) = sock else {
        return spawn();
    };
    let _spawning = SPAWNING.read().unwrap_or_else(PoisonError::into_inner);
    let made = spawn()?;
    if let Some(pid) = pid(&made) {
        register(pid, sock);
    }
    Ok(made)
}

/// [`Command::spawn`], registered for the socket in the command's own environment, if it has one.
pub fn spawn(command: &mut Command) -> io::Result<Child> {
    let sock = command
        .get_envs()
        .find(|(name, _)| *name == SOCKET_ENV)
        .and_then(|(_, value)| value.map(PathBuf::from));
    spawn_with(
        sock.as_deref(),
        || command.spawn(),
        |child| Some(child.id()),
    )
}

/// Whether the process `pid` may ask `sock`: the nearest registered process, `pid` itself first
/// and then up its ancestors, was given it.
#[must_use]
pub fn may_ask(pid: u32, sock: &Path) -> bool {
    drop(SPAWNING.write().unwrap_or_else(PoisonError::into_inner));
    let peers = PEERS.read().unwrap_or_else(PoisonError::into_inner);
    let mut at = pid;
    while at > 1 {
        let Some((parent, started)) = stat(at) else {
            return false;
        };
        let mut given = peers
            .iter()
            .filter(|p| p.pid == at && p.started == started)
            .peekable();
        if given.peek().is_some() {
            return given.any(|p| p.sock == sock);
        }
        at = parent;
    }
    false
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    fn sleeper(sock: Option<&Path>) -> Child {
        let mut command = Command::new("sleep");
        command.arg("30");
        if let Some(sock) = sock {
            command.env(SOCKET_ENV, sock);
        }
        spawn(&mut command).unwrap()
    }

    #[test]
    fn a_process_may_ask_only_the_socket_it_was_given() {
        let (one, two) = (Path::new("/t/one"), Path::new("/t/two"));
        let mut children = [sleeper(Some(one)), sleeper(Some(two)), sleeper(None)];
        let asked = |child: &Child| (may_ask(child.id(), one), may_ask(child.id(), two));
        let answers = children.each_ref().map(asked);
        for child in &mut children {
            let _ = child.kill();
            let _ = child.wait();
        }
        assert_eq!(answers, [(true, false), (false, true), (false, false)]);
        assert!(!may_ask(children[0].id(), one), "it has ended");
    }

    /// The nearest registered process decides: a session started below another one's process does
    /// not get what that one was given.
    #[test]
    fn a_descendant_asks_for_its_nearest_registered_ancestor() {
        let (outer, inner) = (Path::new("/t/outer"), Path::new("/t/inner"));
        let mut command = Command::new("sh");
        command
            .args(["-c", "sleep 30 & echo $!; wait"])
            .env(SOCKET_ENV, outer)
            .stdout(std::process::Stdio::piped());
        let mut root = spawn(&mut command).unwrap();
        let mut line = String::new();
        io::BufRead::read_line(
            &mut io::BufReader::new(root.stdout.take().unwrap()),
            &mut line,
        )
        .unwrap();
        let below: u32 = line.trim().parse().unwrap();
        let inherited = may_ask(below, outer);
        register(below, inner);
        let own = (may_ask(below, outer), may_ask(below, inner));
        // SAFETY: a signal to a process this test started.
        unsafe { libc::kill(below as libc::pid_t, libc::SIGKILL) };
        let _ = root.kill();
        let _ = root.wait();
        assert!(inherited);
        assert_eq!(own, (false, true));
    }
}
