//! #1731 FR-004 (research R3): a child restricted with `restrict_identity_dir` cannot read the
//! identity directory the parent can, and still reaches everything else.

#![cfg(target_os = "linux")]

use crate::identity_probe::{probe, MARKER};

#[test]
fn a_restricted_child_cannot_read_the_identity_directory() {
    let tmp = tempfile::tempdir().unwrap();
    let identity = tmp.path().join("identity");
    std::fs::create_dir(&identity).unwrap();
    std::fs::write(identity.join("key.pem"), MARKER).unwrap();
    let sibling = tmp.path().join("other.txt");
    std::fs::write(&sibling, "ordinary").unwrap();

    let (parent, child, child_sibling) = probe(&identity, &sibling);
    assert!(parent, "the daemon itself keeps reading its key");
    assert!(!child, "the restricted child read the key");
    assert!(child_sibling, "the restriction must not hide other files");
}
