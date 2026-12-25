//! A project the runtime will not share fails by name (feature 027, T103, Edge Cases).
//!
//! The edge case is ordinary: a user keeps one repository on a team NFS share, or on a path their
//! container runtime excludes, and enables the sandbox. What the runtime says about that is
//! `invalid mount config for type "bind"`, which is true and useless — it names a category of
//! configuration, not the project, and there is nothing in it to act on.
//!
//! What this file pins is that the failure reaching the user names **the path** and **the reason**,
//! and that it is a classified `MountRejected` rather than an `Unknown` carrying the runtime's
//! stderr. The distinction is not cosmetic: `Unknown` is the variant FR-034 exists to keep rare,
//! and a failure mode this predictable landing there means every user who hits it gets the search
//! engine instead of the answer.

use micold_core::fleet::sandbox::runtime::RuntimeError;

/// The project that lives somewhere the runtime will not go.
const SHARED: &str = "/mnt/team-share/webapp";

/// The nearer path wins, so a project inside a rejected parent is named as itself.
///
/// Written because the obvious implementation — "the first candidate the message contains" — gets
/// this backwards whenever a mount's parent is also mounted, and blames a directory the user did
/// not register.
#[test]
fn the_project_is_named_rather_than_the_directory_that_contains_it() {
    let parent = std::path::Path::new("/mnt/team-share");
    let project = std::path::Path::new(SHARED);

    let error = RuntimeError::MountRejected {
        path: String::new(),
        detail: format!("bind source path does not exist: {SHARED}"),
    }
    .naming_mount(&[parent, project]);

    assert_eq!(
        error,
        RuntimeError::MountRejected {
            path: SHARED.to_string(),
            detail: format!("bind source path does not exist: {SHARED}"),
        }
    );
}

/// An unattributable rejection still reads as a sentence.
///
/// Empty backticks where a path should be look like a bug in this application rather than a
/// problem with a path, and send the user to the wrong place entirely.
#[test]
fn a_rejection_that_matches_no_mount_still_says_something_useful() {
    let error = RuntimeError::MountRejected {
        path: String::new(),
        detail: "operation not permitted".into(),
    };
    let reason = error.reason();
    assert!(!reason.contains("``"), "{reason}");
    assert!(reason.contains("operation not permitted"), "{reason}");
    assert!(!error.remedy().is_empty());
}
