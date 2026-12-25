//! Where each AI CLI's sign-in lives and how a session finds it (T065, research D13): the host's
//! credential layout, and the symlinks from a CLI's live path to the read-only delivered copy.
//!
//! Moved out of `sandbox` (feature 2492, K2) so the Kubernetes pod keeps it when `sandbox` goes;
//! `sandbox` re-exports every item until then.

use std::path::{Path, PathBuf};

use crate::fleet::sandbox::{CredentialShare, CONTAINER_SECRETS_DIR};

/// Where the host's credentials live, so the mount set can be built without reading the world.
///
/// Passed in rather than looked up, because building the mount set is a pure function and this is
/// the only part of it that is not knowable from the profile. The impure lookup happens once, at
/// the call site, exactly as `settings.rs` does for the home directory.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CredentialLayout {
    /// `~/.gitconfig`.
    pub git_config: Option<PathBuf>,
    /// The AI CLI's sign-in token file (`~/.claude/.credentials.json`), and nothing else of the
    /// CLI's directory: the rest is its session store and the hooks the host's `claude` runs
    /// (FR-004e).
    ///
    /// One entry per provider that has such a file (`AiCliProvider::sandbox_auth_file`), in
    /// `AiCli::ALL`'s order, so Claude Code's comes first. One toggle governs all of them.
    pub ai_cli_auth: Vec<PathBuf>,
    /// Where a container made before #1002 may mount the user's git identity: the SSH agent's
    /// socket and the git credential store. Never mounted (FR-001); looked for only so that an
    /// existing container mounting one is replaced, not adopted ([`crate::fleet::sandbox::MountSet::retired`]).
    pub retired: Vec<PathBuf>,
}

impl CredentialLayout {
    /// The conventional layout under `home`. `ssh_auth_sock` is where the SSH agent's socket is, so
    /// a container made before #1002 that mounts it is recognised ([`Self::retired`]); it is never
    /// mounted.
    ///
    /// Pure and argument-driven: the caller does the two environment lookups. A path is included
    /// whether or not it exists — whether it is *present* is a question for the moment the sandbox
    /// starts, and answering it here would make this function's result depend on when it ran.
    pub fn conventional(home: &Path, ssh_auth_sock: Option<&Path>) -> Self {
        Self {
            git_config: Some(home.join(".gitconfig")),
            ai_cli_auth: crate::sessions::session::AiCli::ALL
                .iter()
                .filter_map(|cli| cli.provider().sandbox_auth_file(home))
                .collect(),
            retired: std::iter::once(home.join(".git-credentials"))
                .chain(ssh_auth_sock.map(Path::to_path_buf))
                .collect(),
        }
    }

    /// The conventional credential files that exist under `home`, named relative to it (never their
    /// contents), for the log line a container session start writes (#1434). `exists` is the
    /// caller's file check, so this stays pure.
    pub fn present_under(home: &Path, exists: impl Fn(&Path) -> bool) -> Vec<String> {
        let layout = Self::conventional(home, None);
        layout
            .git_config
            .iter()
            .chain(layout.ai_cli_auth.iter())
            .filter(|path| exists(path))
            .map(|path| relative_to(home, path))
            .collect()
    }

    pub(crate) fn paths_for(&self, share: CredentialShare) -> Vec<&Path> {
        match share {
            CredentialShare::AiCliAuth => self.ai_cli_auth.iter().map(PathBuf::as_path).collect(),
        }
    }
}

/// `path`'s components under `home`, joined with `/` whatever the host platform (T065): the
/// result names a file in a container home, which is POSIX on every host.
fn relative_to(home: &Path, path: &Path) -> String {
    path.strip_prefix(home)
        .unwrap_or(path)
        .components()
        .map(|part| part.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

/// Where an AI CLI's sign-in at `live` (under `home`) is actually bind-mounted read-only (T065,
/// research D13): a path under [`CONTAINER_SECRETS_DIR`] that keeps `live`'s suffix after `home`,
/// which is what makes this safe to recompute with no cross-process information — see
/// [`ai_cli_sign_in_links`].
fn ai_cli_auth_delivered_path(home: &Path, live: &Path) -> PathBuf {
    PathBuf::from(format!(
        "{CONTAINER_SECRETS_DIR}/ai-cli-auth/{}",
        relative_to(home, live)
    ))
}

/// Which sandbox kind's mount shape [`ai_cli_sign_in_links`] and [`relink_ai_cli_sign_ins`]
/// compute `delivered` for (T065). One relink function, parameterised, rather than two near-
/// identical ones: both kinds skip, remove-then-link and report failures the same way
/// ([`relink_one`]); only where the mount actually put the file differs.
///
/// - **Container**: every CLI's sign-in shares one bind mount tree, so `delivered` has to be
///   reconstructed from `live`'s own suffix after `home` — there is no other way to tell, from
///   inside the sandbox, which file under [`CONTAINER_SECRETS_DIR`] is whose
///   ([`ai_cli_auth_delivered_path`]).
/// - **Pod**: each CLI already gets its own directory Secret, named by the CLI and keyed by
///   `live`'s basename ([`crate::fleet::pod_env::sign_in_dir`]) — the shape the Kubernetes
///   manifest and the pod's own daemon agree on without needing `home` at all, so the pod case
///   does not reuse `ai_cli_auth_delivered_path`'s container-relative scheme.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SecretsBase {
    /// `CONTAINER_SECRETS_DIR/ai-cli-auth/<path-relative-to-home>` (container daemons).
    ContainerAuth,
    /// `kube::credentials::sign_in_dir(cli)/<live's basename>` (pod daemons).
    PodSignIn,
}

impl SecretsBase {
    /// Where `live` (one CLI's sign-in, under `home`) is actually delivered for this base.
    fn delivered(self, cli: crate::sessions::session::AiCli, home: &Path, live: &Path) -> PathBuf {
        match self {
            Self::ContainerAuth => ai_cli_auth_delivered_path(home, live),
            Self::PodSignIn => {
                let name = live
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                PathBuf::from(format!(
                    "{}/{name}",
                    crate::fleet::pod_env::sign_in_dir(cli)
                ))
            }
        }
    }
}

/// `(live, delivered)` for every CLI whose sign-in would land under `home` (the sandbox's own
/// `HOME`, as seen from wherever this runs): `live` is where the CLI itself looks, `delivered` is
/// where `base`'s mount actually puts the file. Self-contained — no host-side [`CredentialLayout`]
/// or profile needed — because this produces the same `delivered` whether computed on the host
/// (building the [`crate::fleet::sandbox::MountSet`]) or inside the sandbox (relinking at session start,
/// [`relink_ai_cli_sign_ins`]).
pub fn ai_cli_sign_in_links(home: &Path, base: SecretsBase) -> Vec<(PathBuf, PathBuf)> {
    crate::sessions::session::AiCli::ALL
        .iter()
        .filter_map(|cli| {
            let live = cli.provider().sandbox_auth_file(home)?;
            Some((live.clone(), base.delivered(*cli, home, &live)))
        })
        .collect()
}

/// Re-creates the symlink from each AI CLI's live sign-in path to where T065's read-only mount
/// actually delivered it, inside the sandbox, at every session start (never run outside a sandbox
/// kind — SC-008 forbids ever touching a host/ssh session's real sign-in file). A pair whose
/// `delivered` does not exist on disk is skipped (that CLI's sign-in was never shared, or the
/// opt-in is off): no dangling link is created. Removes whatever is at `live` first — a stale
/// link from a previous delivery, or (compatibility with containers made before this change) the
/// file itself. A failure on one pair is skipped, never fatal (FR-019): one CLI's sign-in failing
/// to link must not stop a session over another's; this crate is render- and log-free (its own
/// `FR-040`), so the caller logs what [`Self::relink_ai_cli_sign_ins`] leaves out of its result.
pub fn relink_ai_cli_sign_ins(home: &Path, base: SecretsBase) -> Vec<PathBuf> {
    relink_pairs(ai_cli_sign_in_links(home, base))
}

/// [`relink_ai_cli_sign_ins`] over explicit `(live, delivered)` pairs, so a test can point
/// `delivered` somewhere writable (the real ones are under `/run/micold`).
pub fn relink_pairs(links: Vec<(PathBuf, PathBuf)>) -> Vec<PathBuf> {
    links
        .into_iter()
        .filter(|(_, delivered)| delivered.exists())
        .filter_map(|(live, delivered)| relink_one(&live, &delivered))
        .collect()
}

/// Links `live` to `delivered`, clearing whatever is at `live` first. `None` on any failure — a
/// helper for [`relink_ai_cli_sign_ins`] so its tests can assert on the return value.
fn relink_one(live: &Path, delivered: &Path) -> Option<PathBuf> {
    if let Some(parent) = live.parent() {
        std::fs::create_dir_all(parent).ok()?;
    }
    match std::fs::symlink_metadata(live) {
        Ok(_) => std::fs::remove_file(live).ok()?,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => return None,
    }
    #[cfg(unix)]
    let linked = std::os::unix::fs::symlink(delivered, live);
    linked.ok().map(|()| live.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn present_under_names_the_shared_files_found_in_a_home_and_never_their_contents() {
        let home = Path::new("/home/jaro");
        let found = CredentialLayout::present_under(home, |p| {
            p.ends_with(".claude/.credentials.json") || p.ends_with(".gitconfig")
        });
        assert!(found.contains(&".gitconfig".to_string()), "{found:?}");
        assert!(
            found.contains(&".claude/.credentials.json".to_string()),
            "{found:?}"
        );
        assert!(CredentialLayout::present_under(home, |_| false).is_empty());
    }
}
