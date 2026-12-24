//! The git author of a session (#2248, 2126 FR-023, `daemon-config-file` FR-030).
//!
//! The identity comes from, in order: the work order's `git_identity` (the project's author,
//! carried as `GIT_AUTHOR_*`/`GIT_COMMITTER_*` variables), the shared copy `[git] config_file`
//! (`GIT_CONFIG_GLOBAL`), the user's own git configuration (host and SSH). A session with no order of its own (MCP
//! `create_session`, the sidebar) gets the author of the project's last order
//! (`DaemonState::remember_project_identity`). When none resolves the session is told, in
//! [`MISSING_ENV`], where it fails; `user.useConfigOnly` keeps git from inventing an author.

use std::path::Path;
use std::process::{Command, Stdio};

use micold_core::platform::daemon_config::Kind;
use micold_core::workspaces::project_registry::GitIdentity;

/// The session variable that carries [`MISSING_MESSAGE`] when no identity resolves; empty or
/// absent when one does. `scripts/autopilot/preflight.sh` prints it.
pub const MISSING_ENV: &str = "MICOLD_GIT_IDENTITY_MISSING";

/// What the session is told when no git identity resolves.
pub const MISSING_MESSAGE: &str = "no git author identity: set the project's git identity \
(project settings; it reaches a session once a work order for the project has reached this \
daemon), or the daemon's `[git] config_file` (daemon.toml), or `git config --global user.name` / \
`user.email` on this machine";

/// What `git config --get` found for the two keys git needs to commit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Probe {
    /// `user.name` resolves.
    pub name: bool,
    /// `user.email` resolves.
    pub email: bool,
}

/// No identity resolves: the order carries none, and the probe lacks `user.name` or `user.email`
/// (`user.useConfigOnly` needs both). The probe runs only when the order carries no identity.
pub fn identity_missing(order: Option<&GitIdentity>, probe: impl FnOnce() -> Probe) -> bool {
    if order.is_some() {
        return false;
    }
    let found = probe();
    !(found.name && found.email)
}

/// Run `git config --get` for both keys the way the session's git would: its `HOME`, the shared
/// copy as `GIT_CONFIG_GLOBAL` and `cwd` (the nearest existing directory above it, for a worktree
/// not made yet), not the daemon's own.
pub fn probe(home: Option<&Path>, global: Option<&Path>, cwd: Option<&Path>) -> Probe {
    let ask = |key: &str| {
        let mut cmd = Command::new("git");
        cmd.args(["config", "--get", key])
            .env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap_or_default())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        if let Some(home) = home {
            cmd.env("HOME", home);
        }
        if let Some(global) = global {
            cmd.env("GIT_CONFIG_GLOBAL", global);
        }
        if std::env::var_os("GIT_CONFIG_NOSYSTEM").is_some() {
            cmd.env("GIT_CONFIG_NOSYSTEM", "1");
        }
        if let Some(dir) = cwd.and_then(|c| c.ancestors().find(|a| a.is_dir())) {
            cmd.current_dir(dir);
        }
        cmd.status().is_ok_and(|s| s.success())
    };
    Probe {
        name: ask("user.name"),
        email: ask("user.email"),
    }
}

/// Whether a session in `cwd` under `settings` has no identity; logs one `warn` per process when
/// so.
pub fn missing_for(
    settings: &crate::platform::settings::DaemonSettings,
    order: Option<&GitIdentity>,
    cwd: Option<&Path>,
) -> bool {
    let missing = identity_missing(order, || {
        let home = settings
            .home
            .clone()
            .or_else(|| std::env::var_os("HOME").map(std::path::PathBuf::from));
        // The shared copy is the global file of a container or pod session only (as
        // `supervisor::container_git_edits`).
        let global = settings.git_config_file.as_deref().filter(|f| {
            f.is_file() && matches!(settings.kind, Some(Kind::Container | Kind::Kubernetes))
        });
        probe(home.as_deref(), global, cwd)
    });
    if missing {
        // Once per process: every spawn would repeat it.
        static WARNED: std::sync::Once = std::sync::Once::new();
        WARNED.call_once(|| tracing::warn!("{MISSING_MESSAGE}"));
    }
    missing
}

/// Whether this daemon's `[git] config_file` names a complete git author (#2816, FR-022): what a
/// session with no author of its own commits as here. The answer is kept while the file is the same,
/// because every headroom report asks for it, and no longer than [`OwnAuthor::KEPT`], because the
/// file may include another.
#[derive(Debug, Default)]
pub struct OwnAuthor(std::sync::Mutex<Option<OwnAuthorRead>>);

#[derive(Debug)]
struct OwnAuthorRead {
    file: std::path::PathBuf,
    stamp: Option<(std::time::SystemTime, u64)>,
    at: std::time::Instant,
    complete: bool,
}

impl OwnAuthor {
    /// How long an answer stands for an unchanged file.
    const KEPT: std::time::Duration = std::time::Duration::from_secs(10);

    /// Whether `config` gives sessions here an author. Only a container's or a pod's sessions read
    /// the shared copy (as `supervisor::container_git_edits`), so any other kind has none.
    pub fn complete(&self, config: &micold_core::platform::daemon_config::DaemonConfig) -> bool {
        let file = match (config.daemon.kind, &config.git.config_file) {
            (Kind::Container | Kind::Kubernetes, Some(file)) => file,
            _ => return false,
        };
        let stamp = std::fs::metadata(file)
            .and_then(|m| Ok((m.modified()?, m.len())))
            .ok();
        if stamp.is_none() {
            return false;
        }
        let mut last = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(read) = last
            .as_ref()
            .filter(|r| r.file == *file && r.stamp == stamp && r.at.elapsed() < Self::KEPT)
        {
            return read.complete;
        }
        let complete = names_an_author(file);
        *last = Some(OwnAuthorRead {
            file: file.clone(),
            stamp,
            at: std::time::Instant::now(),
            complete,
        });
        complete
    }
}

/// Whether the git configuration `file` alone sets `user.name` and `user.email`, neither blank.
fn names_an_author(file: &Path) -> bool {
    let out = Command::new("git")
        .args(["config", "--includes", "--null", "--file"])
        .arg(file)
        .args(["--get-regexp", r"^user\.(name|email)$"])
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output();
    let Ok(out) = out else { return false };
    let text = String::from_utf8_lossy(&out.stdout);
    // `key LF value NUL`; the last value of a key is the one git uses.
    let value = |key: &str| {
        text.split('\0')
            .filter_map(|entry| entry.split_once('\n'))
            .rfind(|(k, _)| *k == key)
            .is_some_and(|(_, v)| !v.trim().is_empty())
    };
    value("user.name") && value("user.email")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ada() -> GitIdentity {
        GitIdentity {
            name: "Ada".into(),
            email: "ada@example.org".into(),
        }
    }

    #[test]
    fn an_order_identity_short_circuits_the_probe() {
        let missing = identity_missing(Some(&ada()), || panic!("probed"));
        assert!(!missing);
    }

    #[test]
    fn both_keys_must_resolve() {
        let with = |name, email| identity_missing(None, || Probe { name, email });
        assert!(with(false, false));
        assert!(with(true, false), "email only unset");
        assert!(with(false, true), "name only unset");
        assert!(!with(true, true));
    }

    #[test]
    fn the_probe_reads_the_given_home_and_shared_copy() {
        let home = tempfile::tempdir().unwrap();
        let none = probe(Some(home.path()), None, None);
        // The machine's system configuration may name one; only the empty home is ours to check.
        let copy = home.path().join("shared");
        std::fs::write(&copy, "[user]\n\tname = S\n\temail = s@e.test\n").unwrap();
        let shared = probe(Some(home.path()), Some(&copy), None);
        assert_eq!(
            shared,
            Probe {
                name: true,
                email: true
            }
        );
        assert!(!(none.name && none.email) || shared == none);
    }
}
