//! #2081 T017 (FR-005, FR-013): a daemon restarted while it was cloning settles what the last run
//! left before anyone connects: partial clones are deleted, a clone that was running is
//! `failed(interrupted)`, and an entry whose project the catalog no longer has is dropped.

use micold_core::platform::protocol::messages::{CloneReasonWire, CloneStateWire};
use micold_core::trackers::github_url::parse_github_url;
use micold_daemon::platform::state::DaemonState;
use micold_daemon::workspaces::project_clone::{dest_of, Ledger, LEDGER_FILE};

use crate::history::catalog;

#[test]
fn a_restart_settles_the_clones_the_last_run_left() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("root");
    let (kept, orphan) = (
        parse_github_url("https://github.com/o/r").unwrap(),
        parse_github_url("https://github.com/o/gone").unwrap(),
    );
    let dest = dest_of(&root, &kept);
    let mut ledger = Ledger::default();
    ledger.start(&kept, dest.clone());
    ledger.start(&orphan, dest_of(&root, &orphan));
    let file = dir.path().join(LEDGER_FILE);
    ledger.save(&file).unwrap();
    let state = DaemonState::new(catalog(&dest, vec![]));
    state.recover_clones(Some(file.clone()), Some(&root));

    let snapshot = state.catalog_snapshot();
    assert_eq!(
        snapshot.projects[0].clone,
        Some(CloneStateWire::Failed {
            repo: "o/r".into(),
            reason: CloneReasonWire::Interrupted
        })
    );
    assert_eq!(
        snapshot.projects[0].identity.as_str(),
        "remote:github.com/o/r"
    );
    let saved = Ledger::load(&file);
    assert_eq!(saved.entries.keys().collect::<Vec<_>>(), vec!["o/r"]);
}

/// A daemon killed mid-clone leaves `.partial-*` beside the destination; the next start deletes
/// it and leaves finished clones alone.
#[test]
fn kill_mid_clone_leaves_no_partial() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("root");
    let partial = root.join("o").join(".partial-r-1-ff");
    let done = root.join("o").join("done");
    std::fs::create_dir_all(partial.join(".git")).unwrap();
    std::fs::create_dir_all(&done).unwrap();
    let state = DaemonState::new(catalog(&done, vec![]));
    state.recover_clones(None, Some(&root));
    assert!(!partial.exists());
    assert!(done.exists());
}
