//! #2460 M1 (FR-017, FR-019, FR-020, SC-007): a coordinator's state area on a daemon, with real git
//! in a temporary data directory.

use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

use std::sync::Arc;

use micold_daemon::coordination::state_area::{self, DirtyAreas, StateArea, BUNDLE_CAP};

/// Longer than the 2 s settle window, so a slow CI host still sees the commit.
const COMMIT_BOUND: Duration = Duration::from_secs(15);

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .expect("git runs");
    assert!(out.status.success(), "git {args:?}: {out:?}");
    String::from_utf8(out.stdout).unwrap()
}

fn commits(area: &StateArea) -> usize {
    git(&area.worktree(), &["rev-list", "--count", "HEAD"])
        .trim()
        .parse()
        .unwrap()
}

fn clean(area: &StateArea) -> bool {
    git(&area.worktree(), &["status", "--porcelain"])
        .trim()
        .is_empty()
}

fn until(what: &str, ready: impl Fn() -> bool) {
    let start = Instant::now();
    while !ready() {
        assert!(start.elapsed() < COMMIT_BOUND, "timed out waiting: {what}");
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[test]
fn a_new_area_has_the_layout_in_a_worktree_of_its_own_repository() {
    let data = tempfile::tempdir().unwrap();
    let area = StateArea::at(data.path(), "c-1").unwrap();
    assert!(!area.exists());
    assert!(area.ensure("Planner").unwrap(), "created");

    let repo = data.path().join("coordinator-areas").join("c-1");
    assert_eq!(area.repo(), repo);
    assert_eq!(area.worktree(), repo.join(".claude/worktrees/state"));
    let wt = area.worktree();
    for file in ["memory.md", "decisions.md", "notes/.keep", "ledger.md"] {
        assert!(wt.join(file).is_file(), "{file} is there");
    }
    let toml = std::fs::read_to_string(wt.join("coordinator.toml")).unwrap();
    assert!(toml.contains("id = \"c-1\""), "{toml}");
    assert!(toml.contains("name = \"Planner\""), "{toml}");
    assert_eq!(git(&wt, &["branch", "--show-current"]).trim(), "state");
    assert!(clean(&area), "the layout is committed");
    let exclude = std::fs::read_to_string(repo.join(".git/info/exclude")).unwrap();
    assert!(exclude.lines().any(|l| l == ".claude/"), "{exclude}");
    assert!(
        git(&repo, &["remote"]).trim().is_empty(),
        "nothing to push to"
    );
}

/// The kind e2e C7 (SC-007) reads a fresh area by these subjects: the empty root, the layout, then
/// only the runtime's ledger mirror (FR-017). Nothing else is in a new area's history.
#[test]
fn a_new_areas_history_is_the_root_the_layout_and_ledger_writes() {
    let data = tempfile::tempdir().unwrap();
    let area = StateArea::at(data.path(), "c-1").unwrap();
    area.ensure("Planner").unwrap();
    area.write_ledger("- unit u-1\n").unwrap();
    assert_eq!(
        git(&area.worktree(), &["log", "--reverse", "--format=%s"]),
        "Create the repository\nCreate the state area\nUpdate ledger.md\n"
    );
}

#[test]
fn a_second_ensure_reuses_the_area_as_it_is() {
    let data = tempfile::tempdir().unwrap();
    let area = StateArea::at(data.path(), "c-1").unwrap();
    assert!(area.ensure("Planner").unwrap());
    std::fs::write(area.worktree().join("notes/a.md"), "kept").unwrap();
    assert!(!area.ensure("Renamed").unwrap(), "not created again");
    assert_eq!(
        std::fs::read_to_string(area.worktree().join("notes/a.md")).unwrap(),
        "kept"
    );
}

#[test]
fn an_unsafe_coordinator_id_is_refused() {
    let data = tempfile::tempdir().unwrap();
    for id in ["", "..", "a/b", ".hidden", "a\\b"] {
        assert!(StateArea::at(data.path(), id).is_err(), "{id:?} refused");
    }
}

#[test]
fn each_settled_change_is_one_commit() {
    let data = tempfile::tempdir().unwrap();
    let area = StateArea::at(data.path(), "c-1").unwrap();
    area.ensure("Planner").unwrap();
    let _watch = area.watch(&Arc::new(DirtyAreas::default())).unwrap();
    let before = commits(&area);

    std::fs::write(area.worktree().join("notes/first.md"), "one").unwrap();
    std::fs::write(area.worktree().join("decisions.md"), "D1").unwrap();
    until("the change is committed", || {
        commits(&area) == before + 1 && clean(&area)
    });
    let subject = git(&area.worktree(), &["log", "-1", "--format=%s"]);
    assert!(
        subject.contains("decisions.md"),
        "names the paths: {subject}"
    );

    std::fs::write(area.worktree().join("memory.md"), "remember").unwrap();
    until("the second change is committed", || {
        commits(&area) == before + 2 && clean(&area)
    });
}

#[test]
fn a_ledger_write_replaces_and_commits_it() {
    let data = tempfile::tempdir().unwrap();
    let area = StateArea::at(data.path(), "c-1").unwrap();
    area.ensure("Planner").unwrap();
    let before = commits(&area);
    area.write_ledger("# Units\n- u1 running\n").unwrap();
    assert_eq!(
        std::fs::read_to_string(area.worktree().join("ledger.md")).unwrap(),
        "# Units\n- u1 running\n"
    );
    assert_eq!(commits(&area), before + 1);
    assert!(clean(&area));
}

#[test]
fn a_ledger_write_to_an_absent_area_is_not_found() {
    let data = tempfile::tempdir().unwrap();
    let area = StateArea::at(data.path(), "c-1").unwrap();
    let err = area.write_ledger("x").unwrap_err();
    assert_eq!(err.kind(), std::io::ErrorKind::NotFound);
    assert!(!area.repo().exists(), "nothing created");
}

#[test]
fn remove_leaves_no_directory_and_is_idempotent() {
    let data = tempfile::tempdir().unwrap();
    let area = StateArea::at(data.path(), "c-1").unwrap();
    area.ensure("Planner").unwrap();
    area.remove().unwrap();
    assert!(!area.repo().exists());
    assert!(!area.exists());
    area.remove().unwrap();
    assert!(state_area::existing(data.path()).is_empty());
}

/// SC-007, the same daemon: what was written before a restart is there and committed after it.
#[test]
fn the_area_survives_a_reopen_of_the_data_dir() {
    let data = tempfile::tempdir().unwrap();
    {
        let area = StateArea::at(data.path(), "c-1").unwrap();
        area.ensure("Planner").unwrap();
        let _watch = area.watch(&Arc::new(DirtyAreas::default())).unwrap();
        std::fs::write(area.worktree().join("notes/n.md"), "a note").unwrap();
        std::fs::write(area.worktree().join("decisions.md"), "a decision").unwrap();
        until("committed before the restart", || clean(&area));
    }
    assert_eq!(state_area::existing(data.path()), vec!["c-1".to_string()]);
    let area = StateArea::at(data.path(), "c-1").unwrap();
    assert!(area.exists());
    assert!(!area.ensure("Planner").unwrap(), "reused");
    assert_eq!(
        std::fs::read_to_string(area.worktree().join("notes/n.md")).unwrap(),
        "a note"
    );
    let tracked = git(&area.worktree(), &["ls-files"]);
    assert!(tracked.contains("notes/n.md") && tracked.contains("decisions.md"));
    assert!(clean(&area));
}

/// #3041: another `git` in the area (the coordinator's own `status` or `commit`) can hold the index
/// lock when the watcher commits. The change is committed once the lock is gone, with no new write.
#[test]
fn a_change_is_committed_after_a_held_index_lock_is_released() {
    let data = tempfile::tempdir().unwrap();
    let area = StateArea::at(data.path(), "c-1").unwrap();
    area.ensure("Planner").unwrap();
    let dirty = Arc::new(DirtyAreas::default());
    let _watch = area.watch(&dirty).unwrap();
    let index = git(
        &area.worktree(),
        &["rev-parse", "--path-format=absolute", "--git-path", "index"],
    );
    let lock = std::path::PathBuf::from(format!("{}.lock", index.trim()));
    std::fs::write(&lock, "").unwrap();
    let before = commits(&area);

    std::fs::write(area.worktree().join("notes/n.md"), "a note").unwrap();
    // Past the settle window, so the watcher has tried to commit and failed.
    std::thread::sleep(state_area::SETTLE * 2);
    assert_eq!(commits(&area), before, "the lock holds the commit back");
    std::fs::remove_file(&lock).unwrap();

    until("committed once the lock is gone", || {
        commits(&area) == before + 1 && clean(&area) && dirty.take().contains("c-1")
    });
}

/// #2460 M4 (FR-022, US6.1): the bundle of an area holds both branches with their history, and the
/// head it names is the `state` branch's.
#[test]
fn a_bundle_holds_main_and_state_and_names_the_state_head() {
    let data = tempfile::tempdir().unwrap();
    let area = StateArea::at(data.path(), "c-1").unwrap();
    area.ensure("Planner").unwrap();
    std::fs::write(area.worktree().join("notes/old.md"), "kept").unwrap();
    assert!(area.commit_changes().unwrap());
    let state_head = git(area.repo(), &["rev-parse", "refs/heads/state"]);

    let bundle = area.bundle(BUNDLE_CAP).unwrap();
    assert_eq!(bundle.head, state_head.trim());
    let bytes = bundle.bytes.expect("under the cap: the bytes");
    assert_eq!(bundle.size, bytes.len() as u64);

    let file = data.path().join("area.bundle");
    std::fs::write(&file, &bytes).unwrap();
    let heads = git(
        data.path(),
        &["bundle", "list-heads", file.to_str().unwrap()],
    );
    assert!(heads.contains("refs/heads/main"), "{heads}");
    assert!(
        heads.contains(&format!("{} refs/heads/state", state_head.trim())),
        "{heads}"
    );
    let clone = data.path().join("clone");
    git(
        data.path(),
        &[
            "clone",
            "-q",
            "-b",
            "state",
            file.to_str().unwrap(),
            clone.to_str().unwrap(),
        ],
    );
    assert_eq!(
        std::fs::read_to_string(clone.join("notes/old.md")).unwrap(),
        "kept"
    );
}

/// #2460 M4 (FR-022, US6.3): over the cap the bundle is not kept, only its size and head.
#[test]
fn a_bundle_over_the_cap_gives_its_size_and_no_bytes() {
    let data = tempfile::tempdir().unwrap();
    let area = StateArea::at(data.path(), "c-1").unwrap();
    area.ensure("Planner").unwrap();
    let whole = area.bundle(BUNDLE_CAP).unwrap();
    let over = area.bundle(whole.size - 1).unwrap();
    assert_eq!(over.bytes, None);
    assert_eq!((over.head, over.size), (whole.head, whole.size));
}

/// #2460 M4 (FR-022): each commit of the watcher marks the area dirty, so its bundle is sent.
#[test]
fn a_watcher_commit_marks_the_area_dirty() {
    let data = tempfile::tempdir().unwrap();
    let area = StateArea::at(data.path(), "c-1").unwrap();
    area.ensure("Planner").unwrap();
    let dirty = Arc::new(DirtyAreas::default());
    let _watch = area.watch(&dirty).unwrap();
    assert!(dirty.take().is_empty(), "nothing committed yet");

    std::fs::write(area.worktree().join("notes/n.md"), "a note").unwrap();
    until("the commit marks the area", || {
        clean(&area) && dirty.take().contains("c-1")
    });
}

// --- #2460 M5: restore from the orchestrator's backup (FR-024, US6.2) ---------------------------

/// An area of `coordinator` under `data` with `notes/old.md` committed, and its bundle's bytes and
/// `state` head.
fn backed_up(data: &Path) -> (Vec<u8>, String) {
    let area = StateArea::at(data, "c-1").unwrap();
    area.ensure("Planner").unwrap();
    std::fs::write(area.worktree().join("notes/old.md"), "kept").unwrap();
    assert!(area.commit_changes().unwrap());
    let bundle = area.bundle(BUNDLE_CAP).unwrap();
    (bundle.bytes.unwrap(), bundle.head)
}

#[test]
fn a_restore_into_an_empty_data_dir_gives_the_backups_history_files_and_worktree() {
    let (old, new) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (bytes, head) = backed_up(old.path());
    let before = StateArea::at(old.path(), "c-1").unwrap();

    let area = StateArea::at(new.path(), "c-1").unwrap();
    assert_eq!(
        area.restore(&bytes).unwrap(),
        state_area::Restore::Restored { head: head.clone() }
    );
    assert!(area.exists());
    assert_eq!(
        area.worktree(),
        new.path()
            .join("coordinator-areas/c-1/.claude/worktrees/state")
    );
    assert_eq!(
        std::fs::read_to_string(area.worktree().join("notes/old.md")).unwrap(),
        "kept"
    );
    for branch in ["state", "main"] {
        assert_eq!(
            git(area.repo(), &["log", "--format=%H %s", branch]),
            git(before.repo(), &["log", "--format=%H %s", branch]),
            "{branch}'s history"
        );
    }
    assert_eq!(git(&area.worktree(), &["rev-parse", "HEAD"]).trim(), head);
    assert!(clean(&area));
    assert_eq!(
        git(area.repo(), &["status", "--porcelain"]).trim(),
        "",
        "main sees nothing untracked: .claude/ is excluded"
    );
    assert_eq!(
        git(area.repo(), &["remote"]).trim(),
        "",
        "no remote is kept"
    );
    assert!(
        std::fs::read_dir(new.path().join("coordinator-areas"))
            .unwrap()
            .flatten()
            .all(|e| e.file_name() == "c-1"),
        "no temp file is left beside the area"
    );
}

#[test]
fn a_truncated_bundle_is_invalid_and_leaves_no_directory() {
    let (old, new) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (bytes, _) = backed_up(old.path());
    let area = StateArea::at(new.path(), "c-1").unwrap();
    for broken in [&bytes[..bytes.len() / 2], b"not a bundle".as_slice()] {
        let error = area.restore(broken).unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::InvalidData, "{error}");
        assert!(!area.repo().exists(), "nothing is left");
    }
}

#[test]
fn an_existing_area_is_left_as_it_is_and_named_by_its_head() {
    let (old, new) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (bytes, backup) = backed_up(old.path());
    let area = StateArea::at(new.path(), "c-1").unwrap();
    area.ensure("Planner").unwrap();
    let head = git(area.repo(), &["rev-parse", "state"]).trim().to_owned();
    assert_ne!(head, backup);
    assert_eq!(
        area.restore(&bytes).unwrap(),
        state_area::Restore::Existing { head: head.clone() }
    );
    assert!(!area.worktree().join("notes/old.md").exists());
    assert_eq!(git(area.repo(), &["rev-parse", "state"]).trim(), head);
}

/// An area whose worktree is lost but whose history is kept counts as existing: the restore adds
/// the worktree again on its own `state` branch and leaves the backup unused.
#[test]
fn an_area_with_a_lost_worktree_and_its_history_is_repaired_not_restored() {
    let (old, new) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (bytes, backup) = backed_up(old.path());
    let area = StateArea::at(new.path(), "c-1").unwrap();
    area.ensure("Planner").unwrap();
    let head = git(area.repo(), &["rev-parse", "state"]).trim().to_owned();
    assert_ne!(head, backup);
    std::fs::remove_dir_all(area.worktree()).unwrap();
    assert!(!area.exists());

    assert_eq!(
        area.restore(&bytes).unwrap(),
        state_area::Restore::Existing { head: head.clone() }
    );
    assert!(area.exists());
    assert_eq!(git(&area.worktree(), &["rev-parse", "HEAD"]).trim(), head);
    assert!(!area.worktree().join("notes/old.md").exists());
}

/// FR-024, plan Design 8 *No answer*: a session start's `ensure` and a restore take one area in
/// turn, so whichever runs second finds the first's whole area and makes nothing of its own.
#[test]
fn a_start_racing_a_restore_finds_the_area_the_restore_made_or_keeps_its_own() {
    let old = tempfile::tempdir().unwrap();
    let (bytes, backup) = backed_up(old.path());
    for _ in 0..4 {
        let new = tempfile::tempdir().unwrap();
        let area = StateArea::at(new.path(), "c-1").unwrap();
        let (restored, created) = std::thread::scope(|scope| {
            let restoring = scope.spawn(|| area.restore(&bytes).unwrap());
            let created = area.ensure("Planner").unwrap();
            (restoring.join().unwrap(), created)
        });
        let head = git(area.repo(), &["rev-parse", "state"]).trim().to_owned();
        match restored {
            state_area::Restore::Restored { head: made } => {
                assert!(!created, "the start found the restored area");
                assert_eq!(
                    (made.as_str(), head.as_str()),
                    (backup.as_str(), backup.as_str())
                );
            }
            state_area::Restore::Existing { head: found } => {
                assert!(created, "the restore found the start's area");
                assert_eq!(found, head);
            }
        }
    }
}
