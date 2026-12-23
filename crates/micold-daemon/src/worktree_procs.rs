//! The processes of a worktree's sessions, found again after the daemon lost hold of them (#2763).
//!
//! A session's teardown signals its process group, which misses a helper that started a group of
//! its own, a process left by an earlier daemon, and a start that lost a race with a delete. Every
//! session process is therefore spawned with [`SESSION_CWD_VAR`], which its descendants inherit,
//! and these functions find them by it. The scan reads `/proc`, so it does nothing off Linux.
//!
//! A long-lived program first launched from a session (a build server, an editor) inherits the
//! variable too and is killed with the worktree. That is accepted: no process may leak. Each kill
//! is logged.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

/// The working directory a session was started in, set on every process the daemon spawns for one.
pub const SESSION_CWD_VAR: &str = "MICOLD_SESSION_CWD";

/// Kill every session process started in `worktree` (any of its spellings), and wait briefly for
/// them to go. Returns how many were signalled. Blocking.
pub fn end_in(worktree: &[PathBuf]) -> usize {
    // In any mount namespace: a CLI's own sandbox wraps its commands in one.
    imp::end_matching(Scope::AnyMounts, &|proc| {
        proc.cwd_var
            .as_deref()
            .is_some_and(|cwd| worktree.iter().any(|dir| cwd == dir))
    })
}

/// Kill every session process whose worktree no longer exists. A process started without the
/// variable is found by the `--resume` or `--session-id` of one of `gone_ids` (sessions of a
/// removed worktree), and only while it still runs in a removed worktree. Returns how many were
/// signalled. Blocking.
pub fn sweep(gone_ids: &[String]) -> usize {
    imp::end_matching(Scope::OwnMounts, &|proc| {
        proc.cwd_var.as_deref().is_some_and(worktree_removed)
            || (proc.cwd.as_deref().is_some_and(worktree_removed)
                && proc.args.windows(2).any(|pair| {
                    (pair[0] == "--resume" || pair[0] == "--session-id")
                        && gone_ids.contains(&pair[1])
                }))
    })
}

/// Whether `cwd` names a `<repo>/.claude/worktrees/<name>` that is gone while its repository is
/// still there. A repository that is missing too may only be an unmounted disk.
pub fn worktree_removed(cwd: &Path) -> bool {
    let mut up = cwd.ancestors().skip(1);
    let (Some(worktrees), Some(claude), Some(repo)) = (up.next(), up.next(), up.next()) else {
        return false;
    };
    worktrees.ends_with(".claude/worktrees")
        && claude.ends_with(".claude")
        && repo.is_dir()
        // Not even a link: one into an unmounted disk is a worktree that may still be there.
        && absent(cwd)
        // A directory that cannot be read, or a link to an unmounted one, proves nothing.
        && match std::fs::read_dir(worktrees) {
            Ok(_) => true,
            Err(e) => {
                e.kind() == ErrorKind::NotFound
                    && absent(worktrees)
                    && (claude.is_dir() || absent(claude))
            }
        }
}

/// Whether nothing at all is at `path`, not even a dangling link.
fn absent(path: &Path) -> bool {
    matches!(std::fs::symlink_metadata(path), Err(e) if e.kind() == ErrorKind::NotFound)
}

/// Which processes a scan looks at.
#[derive(Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
enum Scope {
    AnyMounts,
    /// Only those that see the filesystem this daemon sees, so a path's absence means the same.
    OwnMounts,
}

/// What a process says about the session that started it.
struct Found {
    cwd_var: Option<PathBuf>,
    /// Where it runs now, without the kernel's ` (deleted)` mark.
    cwd: Option<PathBuf>,
    args: Vec<String>,
}

#[cfg(target_os = "linux")]
mod imp {
    use std::os::unix::ffi::OsStrExt;
    use std::time::{Duration, Instant};

    use super::{Found, Scope, SESSION_CWD_VAR};

    /// How long the killed processes get to go, and newly forked ones to be found.
    const GONE_WITHIN: Duration = Duration::from_secs(2);

    pub(super) fn end_matching(scope: Scope, matches: &dyn Fn(&Found) -> bool) -> usize {
        let deadline = Instant::now() + GONE_WITHIN;
        let mut signalled = std::collections::HashSet::new();
        loop {
            let found = scan(scope, matches);
            for pid in &found {
                if signalled.insert(*pid) {
                    // The program name only: arguments can hold secrets and prompts (010 FR-047).
                    let program =
                        std::fs::read_to_string(format!("/proc/{pid}/comm")).unwrap_or_default();
                    tracing::info!(pid, program = %program.trim_end(), "killing a session process");
                }
                // SAFETY: `kill` borrows no memory; a pid that is already gone is an ignored error.
                unsafe { libc::kill(*pid, libc::SIGKILL) };
            }
            if found.is_empty() || Instant::now() >= deadline {
                return signalled.len();
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// The matching processes in `scope`: a sandbox's processes show up in its host's `/proc` with
    /// paths that may mean something else there. A zombie has no environment or arguments, so it is
    /// never matched.
    fn scan(scope: Scope, matches: &dyn Fn(&Found) -> bool) -> Vec<libc::pid_t> {
        let own_pid = std::process::id();
        let own_mounts = std::fs::read_link("/proc/self/ns/mnt").ok();
        let Ok(entries) = std::fs::read_dir("/proc") else {
            return Vec::new();
        };
        entries
            .filter_map(|entry| {
                let pid: u32 = entry.ok()?.file_name().to_str()?.parse().ok()?;
                if pid == own_pid || pid == 1 {
                    return None;
                }
                let proc = format!("/proc/{pid}");
                // Unreadable for another user's process, which is not this daemon's to end.
                let environ = std::fs::read(format!("{proc}/environ")).ok()?;
                if scope == Scope::OwnMounts
                    && std::fs::read_link(format!("{proc}/ns/mnt")).ok() != own_mounts
                {
                    return None;
                }
                let prefix = format!("{SESSION_CWD_VAR}=");
                let found = Found {
                    cwd_var: environ
                        .split(|b| *b == 0)
                        .find_map(|var| var.strip_prefix(prefix.as_bytes()))
                        .map(|value| std::ffi::OsStr::from_bytes(value).into()),
                    cwd: std::fs::read_link(format!("{proc}/cwd")).ok().map(|cwd| {
                        let cwd = cwd.into_os_string().into_encoded_bytes();
                        let cwd = cwd.strip_suffix(b" (deleted)").unwrap_or(&cwd);
                        std::ffi::OsStr::from_bytes(cwd).into()
                    }),
                    args: std::fs::read(format!("{proc}/cmdline"))
                        .unwrap_or_default()
                        .split(|b| *b == 0)
                        .map(|arg| String::from_utf8_lossy(arg).into_owned())
                        .collect(),
                };
                let pid = libc::pid_t::try_from(pid).ok()?;
                matches(&found).then_some(pid)
            })
            .collect()
    }
}

#[cfg(not(target_os = "linux"))]
mod imp {
    use super::{Found, Scope};

    pub(super) fn end_matching(_scope: Scope, _matches: &dyn Fn(&Found) -> bool) -> usize {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_missing_worktree_of_an_existing_repository_counts_as_removed() {
        let repo = tempfile::tempdir().unwrap();
        let worktree = repo.path().join(".claude/worktrees/gone");
        assert!(worktree_removed(&worktree));
        std::fs::create_dir_all(&worktree).unwrap();
        assert!(!worktree_removed(&worktree));
        assert!(!worktree_removed(Path::new("/nowhere/.claude/worktrees/x")));
        assert!(!worktree_removed(&repo.path().join("some/missing/dir")));
    }

    #[cfg(unix)]
    #[test]
    fn a_worktree_that_cannot_be_looked_at_does_not_count_as_removed() {
        use std::os::unix::fs::symlink;

        let repo = tempfile::tempdir().unwrap();
        let worktrees = repo.path().join(".claude/worktrees");
        let worktree = worktrees.join("w");
        std::fs::create_dir_all(&worktrees).unwrap();
        // A stat that fails for another reason than absence: a link to itself.
        symlink(&worktree, &worktree).unwrap();
        assert!(!worktree_removed(&worktree));

        // A worktree that is itself a link into an unmounted disk.
        std::fs::remove_file(&worktree).unwrap();
        symlink(repo.path().join("unmounted"), &worktree).unwrap();
        assert!(!worktree_removed(&worktree));

        std::fs::remove_file(&worktree).unwrap();
        std::fs::remove_dir(&worktrees).unwrap();
        symlink(repo.path().join("unmounted"), &worktrees).unwrap();
        assert!(!worktree_removed(&worktree));

        std::fs::remove_file(&worktrees).unwrap();
        std::fs::remove_dir(repo.path().join(".claude")).unwrap();
        symlink(repo.path().join("unmounted"), repo.path().join(".claude")).unwrap();
        assert!(!worktree_removed(&worktree));
    }
}
