//! How a session in a pod finds each AI CLI's sign-in (T065, research D13): the symlinks from a
//! CLI's live path to the read-only copy its Secret delivers.

use std::path::{Path, PathBuf};

/// Where a pod mounts the sign-in whose live path is `live`: each CLI has its own directory Secret
/// ([`crate::fleet::pod_env::sign_in_dir`]), keyed by `live`'s basename.
fn delivered(cli: crate::sessions::session::AiCli, live: &Path) -> PathBuf {
    let dir = PathBuf::from(crate::fleet::pod_env::sign_in_dir(cli));
    match live.file_name() {
        Some(name) => dir.join(name),
        None => dir,
    }
}

/// `(live, delivered)` for every CLI whose sign-in would land under `home` (the pod's own `HOME`):
/// `live` is where the CLI itself looks, `delivered` is where the mount puts the file.
pub fn ai_cli_sign_in_links(home: &Path) -> Vec<(PathBuf, PathBuf)> {
    crate::sessions::session::AiCli::ALL
        .iter()
        .filter_map(|cli| {
            let live = cli.provider().sandbox_auth_file(home)?;
            let delivered = delivered(*cli, &live);
            Some((live, delivered))
        })
        .collect()
}

/// Re-creates the symlink from each AI CLI's live sign-in path to where T065's read-only mount
/// actually delivered it, inside the pod, at every session start. A pair whose
/// `delivered` does not exist on disk is skipped (that CLI's sign-in was never shared, or the
/// opt-in is off): no dangling link is created. Removes whatever is at `live` first — a stale
/// link from a previous delivery, or (compatibility with containers made before this change) the
/// file itself. A failure on one pair is skipped, never fatal (FR-019): one CLI's sign-in failing
/// to link must not stop a session over another's; this crate is render- and log-free (its own
/// `FR-040`), so the caller logs what [`Self::relink_ai_cli_sign_ins`] leaves out of its result.
pub fn relink_ai_cli_sign_ins(home: &Path) -> Vec<PathBuf> {
    relink_pairs(ai_cli_sign_in_links(home))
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

    /// A fake delivered file creates the expected symlink at the live path, and the return value names
    /// it.
    #[test]
    fn relink_links_the_live_path_to_the_delivered_file() {
        let tmp = tempfile::tempdir().unwrap();
        let live = &tmp.path().join("home/.claude/.credentials.json");
        let delivered = &tmp.path().join("secrets/.credentials.json");
        std::fs::create_dir_all(delivered.parent().unwrap()).unwrap();
        std::fs::write(delivered, b"token").unwrap();

        let relinked = relink_pairs(vec![(live.clone(), delivered.clone())]);
        assert_eq!(relinked, vec![live.clone()]);
        assert_eq!(std::fs::read_link(live).unwrap(), *delivered);
        assert_eq!(std::fs::read(live).unwrap(), b"token");
    }

    /// Calling it again when the link already points at the right target is a no-op: no error, same
    /// return.
    #[test]
    fn relink_run_twice_is_a_no_op() {
        let tmp = tempfile::tempdir().unwrap();
        let live = tmp.path().join("home/.claude/.credentials.json");
        let delivered = tmp.path().join("secrets/.credentials.json");
        std::fs::create_dir_all(delivered.parent().unwrap()).unwrap();
        std::fs::write(&delivered, b"token").unwrap();

        let first = relink_pairs(vec![(live.clone(), delivered.clone())]);
        let second = relink_pairs(vec![(live, delivered)]);
        assert_eq!(first, second);
    }

    /// A CLI whose `delivered` file does not exist (never shared, or the opt-in is off) is skipped: no
    /// link is created and no error is raised for the others.
    #[test]
    fn relink_skips_a_cli_with_no_delivered_file() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path();
        // Nothing delivered under this home at all.
        let relinked = relink_ai_cli_sign_ins(home);
        assert_eq!(relinked, Vec::<PathBuf>::new());
        assert!(!home.join(".claude").join(".credentials.json").exists());
    }

    /// T065: the pod's relink targets the file the pod's Secret mount delivers: the live sign-in's
    /// basename under its CLI's own directory.
    #[test]
    fn the_pod_relink_targets_claudes_own_sign_in_directory() {
        use crate::sessions::session::AiCli;

        let home = Path::new("/data/home");
        let live = AiCli::ClaudeCode
            .provider()
            .sandbox_auth_file(home)
            .expect("claude has a sign-in path");
        let name = live.file_name().unwrap().to_str().unwrap();
        let (_, delivered) = ai_cli_sign_in_links(home)
            .into_iter()
            .find(|(l, _)| *l == live)
            .expect("claude is among the pod's sign-in links");
        let dir = crate::fleet::pod_env::sign_in_dir(AiCli::ClaudeCode);
        assert_eq!(delivered, PathBuf::from(format!("{dir}/{name}")));
    }
}
