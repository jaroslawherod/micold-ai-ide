//! The one-time upgrade notice of the explicit session environment (#2175, FR-046).
//!
//! The first start of a daemon with the rule works out the names of the variables it inherited
//! that sessions and setup scripts no longer get, and keeps them in `<data_dir>/env-notice.pending`
//! (names only) until a client says it showed them (`ClientMsg::EnvNoticeAck`). The marker
//! `<data_dir>/env-notice` is written only then, so a crash before the acknowledgement repeats the
//! notice rather than loses it, and once the marker exists the notice never comes again.

use std::io;
use std::path::{Path, PathBuf};

const MARKER: &str = "env-notice";
const PENDING: &str = "env-notice.pending";

/// The notice files under one data directory.
#[derive(Debug, Clone)]
pub struct EnvNotice {
    dir: PathBuf,
}

impl EnvNotice {
    /// The notice kept under `dir`.
    #[must_use]
    pub fn new(dir: &Path) -> Self {
        Self {
            dir: dir.to_path_buf(),
        }
    }

    /// At start: with no marker and nothing pending, keep the names `inherited` has that
    /// [`micold_core::sessions::session_env::build`] leaves out for `allowlist`. A start with nothing to say
    /// writes the marker at once. A leftover pending file beside a marker is removed.
    ///
    /// # Errors
    /// The files could not be written.
    pub fn prepare(&self, inherited: &[(String, String)], allowlist: &[String]) -> io::Result<()> {
        if self.dir.join(MARKER).exists() {
            let _ = std::fs::remove_file(self.dir.join(PENDING));
            return Ok(());
        }
        if self.dir.join(PENDING).exists() {
            return Ok(());
        }
        let names = micold_core::sessions::session_env::dropped_names(inherited, allowlist);
        if names.is_empty() {
            micold_core::platform::owner_only::write(&self.dir, MARKER, b"")?;
        } else {
            micold_core::platform::owner_only::write(
                &self.dir,
                PENDING,
                names.join("\n").as_bytes(),
            )?;
        }
        Ok(())
    }

    /// The names still to tell a person, or `None` when the notice is over.
    #[must_use]
    pub fn pending(&self) -> Option<Vec<String>> {
        let text = std::fs::read_to_string(self.dir.join(PENDING)).ok()?;
        let names: Vec<String> = text
            .lines()
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .map(str::to_owned)
            .collect();
        (!names.is_empty()).then_some(names)
    }

    /// A client showed the notice: write the marker, then drop the pending names.
    ///
    /// # Errors
    /// The marker could not be written; the notice stays pending then.
    pub fn acknowledge(&self) -> io::Result<()> {
        if !self.dir.join(PENDING).exists() {
            return Ok(());
        }
        micold_core::platform::owner_only::write(&self.dir, MARKER, b"")?;
        let _ = std::fs::remove_file(self.dir.join(PENDING));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inherited() -> Vec<(String, String)> {
        vec![
            ("PATH".into(), "/bin".into()),
            ("B_SECRET".into(), "value-b".into()),
            ("A_SECRET".into(), "value-a".into()),
        ]
    }

    #[test]
    fn the_first_start_keeps_the_dropped_names_sorted_and_never_a_value() {
        let dir = tempfile::tempdir().unwrap();
        let notice = EnvNotice::new(dir.path());
        notice.prepare(&inherited(), &[]).unwrap();
        assert_eq!(
            notice.pending(),
            Some(vec!["A_SECRET".into(), "B_SECRET".into()])
        );
        let kept = std::fs::read_to_string(dir.path().join(PENDING)).unwrap();
        assert!(!kept.contains("value-"));
        assert!(
            !dir.path().join(MARKER).exists(),
            "no marker before the notice is shown"
        );
    }

    #[test]
    fn the_notice_repeats_until_acknowledged_then_never() {
        let dir = tempfile::tempdir().unwrap();
        let notice = EnvNotice::new(dir.path());
        notice.prepare(&inherited(), &[]).unwrap();
        // A crash before the acknowledgement: the next start finds it still pending.
        let again = EnvNotice::new(dir.path());
        again.prepare(&inherited(), &[]).unwrap();
        assert!(again.pending().is_some());
        again.acknowledge().unwrap();
        assert_eq!(again.pending(), None);
        assert!(dir.path().join(MARKER).exists());
        again.prepare(&inherited(), &[]).unwrap();
        assert_eq!(
            again.pending(),
            None,
            "once the marker exists it is not raised again"
        );
    }

    #[test]
    fn nothing_dropped_writes_the_marker_without_a_notice() {
        let dir = tempfile::tempdir().unwrap();
        let notice = EnvNotice::new(dir.path());
        notice
            .prepare(&[("PATH".into(), "/bin".into())], &[])
            .unwrap();
        assert_eq!(notice.pending(), None);
        assert!(dir.path().join(MARKER).exists());
    }

    #[test]
    fn names_on_the_daemon_wide_allowlist_are_not_listed() {
        let dir = tempfile::tempdir().unwrap();
        let notice = EnvNotice::new(dir.path());
        notice.prepare(&inherited(), &["A_SECRET".into()]).unwrap();
        assert_eq!(notice.pending(), Some(vec!["B_SECRET".into()]));
    }
}
