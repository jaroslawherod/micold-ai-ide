//! The files that hold a provisioned daemon's secrets (#1957, FR-023, research D3): its SSH private
//! key and an uploaded image archive. Each is an owner-only file in an owner-only directory of its
//! own; no secret value is in the database, a reply, a log line, a progress line or an audit entry.

use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};

use micold_core::orchestrator::redact::Secret;
use micold_core::owner_only;
use micold_core::protocol::routing::WireDaemonId;

/// The key file's name.
pub const KEY_FILE: &str = "ssh_key";
/// The image archive's name.
pub const ARCHIVE_FILE: &str = "image.tar";

/// Where the secret files of every provisioned daemon live: `<root>/<daemon id>/`.
#[derive(Debug, Clone)]
pub struct SecretFiles {
    root: PathBuf,
}

impl SecretFiles {
    /// The files under `root`, which is made owner-only when the first file is written.
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    fn dir(&self, daemon_id: &str) -> io::Result<PathBuf> {
        // The id names a directory: only a valid daemon id does (no `..`, no separator).
        WireDaemonId::new(daemon_id)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "not a valid daemon id"))?;
        Ok(self.root.join(daemon_id))
    }

    /// Where daemon `daemon_id`'s private key is (or will be).
    pub fn key_path(&self, daemon_id: &str) -> io::Result<PathBuf> {
        Ok(self.dir(daemon_id)?.join(KEY_FILE))
    }

    /// Where daemon `daemon_id`'s image archive is (or will be).
    pub fn archive_path(&self, daemon_id: &str) -> io::Result<PathBuf> {
        Ok(self.dir(daemon_id)?.join(ARCHIVE_FILE))
    }

    /// Store `key` (a PEM private key) for `daemon_id`, readable by this user only.
    pub fn write_key(&self, daemon_id: &str, key: &Secret<String>) -> io::Result<PathBuf> {
        let dir = self.dir(daemon_id)?;
        owner_only::ensure_dir(&self.root)?;
        owner_only::write(&dir, KEY_FILE, key.expose().as_bytes())
    }

    /// Store an image archive for `daemon_id`, readable by this user only; `fill` writes it (a
    /// stream copy). On a failure the previous archive stays as it was.
    pub fn write_archive(
        &self,
        daemon_id: &str,
        fill: impl FnOnce(&mut File) -> io::Result<()>,
    ) -> io::Result<PathBuf> {
        let dir = self.dir(daemon_id)?;
        owner_only::ensure_dir(&self.root)?;
        owner_only::write_with(&dir, ARCHIVE_FILE, fill)
    }

    /// Delete every secret file of `daemon_id`; none is fine.
    pub fn remove(&self, daemon_id: &str) -> io::Result<()> {
        match std::fs::remove_dir_all(self.dir(daemon_id)?) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }

    /// The root directory.
    pub fn root(&self) -> &Path {
        &self.root
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write as _;

    fn files() -> (tempfile::TempDir, SecretFiles) {
        let dir = tempfile::tempdir().unwrap();
        let files = SecretFiles::new(dir.path().join("provisioning"));
        (dir, files)
    }

    #[test]
    fn a_key_is_written_whole_and_owner_only() {
        let (_dir, files) = files();
        let key = Secret::new("-----BEGIN OPENSSH PRIVATE KEY-----\nabc\n".to_owned());
        let path = files.write_key("d1", &key).unwrap();
        assert_eq!(path, files.key_path("d1").unwrap());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), *key.expose());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode(&path), 0o600);
            assert_eq!(mode(path.parent().unwrap()), 0o700);
            assert_eq!(mode(files.root()), 0o700);
        }
    }

    #[test]
    fn a_failed_archive_write_leaves_the_earlier_archive() {
        let (_dir, files) = files();
        let path = files
            .write_archive("d1", |f| f.write_all(b"first"))
            .unwrap();
        let failed = files.write_archive("d1", |f| {
            f.write_all(b"half")?;
            Err(io::Error::other("cut"))
        });
        assert!(failed.is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"first");
    }

    #[test]
    fn an_id_that_is_not_a_daemon_id_names_no_path() {
        let (_dir, files) = files();
        for bad in ["../x", "a/b", "", "D1"] {
            assert!(files.key_path(bad).is_err(), "{bad}");
            assert!(files.write_key(bad, &Secret::new("k".into())).is_err());
        }
    }

    #[test]
    fn remove_deletes_the_daemons_files_and_forgives_none() {
        let (_dir, files) = files();
        let path = files.write_key("d1", &Secret::new("k".into())).unwrap();
        files.remove("d1").unwrap();
        assert!(!path.exists());
        files.remove("d1").unwrap();
    }
}
