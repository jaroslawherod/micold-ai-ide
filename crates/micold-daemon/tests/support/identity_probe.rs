//! The #1731 identity-directory probe, shared by the default suite (`identity_guard.rs`) and the
//! container suite (`sandbox_real_identity_hidden.rs`): a marker the parent can read and a child
//! restricted with `restrict_identity_dir` cannot.

use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::Command;

pub const MARKER: &str = "micold-identity-marker-5d21";

/// `(parent can read the marker, child can read it, child can still read a sibling file)`.
pub fn probe(identity_dir: &Path, sibling: &Path) -> (bool, bool, bool) {
    let marker = identity_dir.join("key.pem");
    let parent = std::fs::read_to_string(&marker).is_ok_and(|s| s.contains(MARKER));
    let cat = |file: &Path, guard: bool| -> bool {
        let mut cmd = Command::new("cat");
        cmd.arg(file);
        if guard {
            let dir = identity_dir.to_owned();
            // SAFETY: only Landlock syscalls (and allocation, safe after fork under glibc).
            unsafe {
                cmd.pre_exec(move || micold_daemon::identity_guard::restrict_identity_dir(&dir));
            }
        }
        cmd.output().is_ok_and(|o| o.status.success())
    };
    (parent, cat(&marker, true), cat(sibling, true))
}
