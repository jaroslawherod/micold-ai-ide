//! #2460 M1 (FR-017, FR-019, FR-020, SC-007): a coordinator's state area on a daemon, with real git
//! in a temporary data directory.

use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

use micold_daemon::state_area::{self, StateArea};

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
    let _watch = area.watch().unwrap();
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
        let _watch = area.watch().unwrap();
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
