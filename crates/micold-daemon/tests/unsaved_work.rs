//! What a worker's daemon says is unsaved, on real repositories (#2915 T026, FR-018, research R9).

use std::path::{Path, PathBuf};
use std::process::Command;

use micold_core::workspaces::unsaved::{FileState, ReadState, UnsavedWork, Why};
use micold_daemon::workspaces::unsaved_work::{check, keep_saved};

/// A clone of a bare remote with one pushed commit on `main`.
struct Repo {
    dir: tempfile::TempDir,
}

fn git(dir: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

impl Repo {
    fn new() -> Self {
        let repo = Self {
            dir: tempfile::tempdir().unwrap(),
        };
        let at = repo.dir.path();
        git(at, &["init", "-q", "--bare", "-b", "main", "remote.git"]);
        git(at, &["clone", "-q", "remote.git", "work"]);
        repo.commit("a.txt", "first");
        std::fs::write(repo.root().join(".gitignore"), "target/\n").unwrap();
        repo.git(&["add", "."]);
        repo.git(&["commit", "-qm", "ignore"]);
        repo.git(&["push", "-q", "origin", "HEAD:main"]);
        repo
    }

    fn root(&self) -> PathBuf {
        self.dir.path().canonicalize().unwrap().join("work")
    }

    fn git(&self, args: &[&str]) -> String {
        git(&self.root(), args)
    }

    fn commit(&self, file: &str, subject: &str) -> String {
        commit(&self.root(), file, subject)
    }

    async fn check(&self) -> UnsavedWork {
        self.check_knowing(&[]).await
    }

    async fn check_knowing(&self, saved: &[String]) -> UnsavedWork {
        check(vec![("api".into(), self.root())], saved.to_vec(), None).await
    }
}

fn commit(dir: &Path, file: &str, subject: &str) -> String {
    std::fs::write(dir.join(file), subject).unwrap();
    git(dir, &["add", file]);
    git(dir, &["commit", "-qm", subject]);
    git(dir, &["rev-parse", "HEAD"])
}

fn subjects(work: &UnsavedWork) -> Vec<String> {
    let of = |r: &micold_core::workspaces::unsaved::RepositoryUnsaved| {
        r.commits
            .iter()
            .map(|c| c.subject.clone())
            .collect::<Vec<_>>()
    };
    work.repositories.iter().flat_map(of).collect()
}

fn files(work: &UnsavedWork) -> Vec<(String, FileState)> {
    let all = work.repositories.iter().flat_map(|r| r.files.iter());
    all.map(|f| (f.path.clone(), f.state)).collect()
}

#[tokio::test]
async fn pushed_work_and_ignored_files_are_nothing_unsaved() {
    let repo = Repo::new();
    std::fs::create_dir(repo.root().join("target")).unwrap();
    std::fs::write(repo.root().join("target/big"), "x").unwrap();
    let work = repo.check().await;
    assert!(work.is_empty(), "{work:?}");
}

#[tokio::test]
async fn each_kind_of_unsaved_work_is_listed() {
    let repo = Repo::new();
    std::fs::write(repo.root().join("a.txt"), "stashed").unwrap();
    repo.git(&["stash", "push", "-qm", "for later"]);
    repo.commit("b.txt", "not pushed");
    std::fs::write(repo.root().join("a.txt"), "changed").unwrap();
    std::fs::create_dir(repo.root().join("new")).unwrap();
    std::fs::write(repo.root().join("new/ü \n.txt"), "").unwrap();
    std::fs::write(repo.root().join("staged"), "").unwrap();
    repo.git(&["add", "staged"]);

    let work = repo.check().await;
    assert_eq!(work.read, ReadState::Read);
    let api = &work.repositories[0];
    assert_eq!(api.label, "api");
    assert_eq!(
        files(&work),
        [
            ("a.txt".to_owned(), FileState::Changed),
            ("staged".to_owned(), FileState::Changed),
            ("new/ü ?.txt".to_owned(), FileState::Untracked),
        ]
    );
    assert_eq!(api.files_total, 3);
    assert_eq!(
        (subjects(&work), api.commits_total),
        (vec!["not pushed".into()], 1)
    );
    assert_eq!(api.stashes.len(), 1);
    assert!(api.stashes[0].contains("for later"), "{:?}", api.stashes);
}

#[tokio::test]
async fn commits_on_any_branch_a_detached_head_and_a_second_worktree_count() {
    let repo = Repo::new();
    repo.git(&["switch", "-qc", "side"]);
    repo.commit("side.txt", "on a side branch");
    repo.git(&["switch", "-q", "--detach", "origin/main"]);
    repo.commit("detached.txt", "on no branch");
    // Inside the first one, where it must not be read as an untracked folder.
    let second = repo.root().join("trees/second");
    let at = second.to_str().unwrap();
    repo.git(&["worktree", "add", "-q", "--detach", at, "origin/main"]);
    commit(&second, "second.txt", "in the second worktree");
    std::fs::write(second.join("draft"), "").unwrap();

    let work = repo.check().await;
    let mut found = subjects(&work);
    found.sort();
    assert_eq!(
        found,
        ["in the second worktree", "on a side branch", "on no branch"]
    );
    assert_eq!(
        files(&work),
        [("trees/second/draft".to_owned(), FileState::Untracked)]
    );

    // Its folder is gone, its commit is not.
    std::fs::remove_dir_all(&second).unwrap();
    let work = repo.check().await;
    assert_eq!(work.repositories[0].commits_total, 3, "{work:?}");
}

#[tokio::test]
async fn a_pushed_commit_stays_saved_when_its_branch_is_deleted_and_pruned() {
    let repo = Repo::new();
    repo.git(&["switch", "-qc", "topic"]);
    repo.commit("t.txt", "topic");
    repo.git(&["push", "-q", "origin", "topic"]);
    keep_saved(&repo.root()).await.unwrap();
    git(
        &repo.dir.path().join("remote.git"),
        &["branch", "-qD", "topic"],
    );
    repo.git(&["fetch", "-q", "--prune"]);
    assert!(repo.check().await.is_empty());
    // What was added after the push is not.
    repo.commit("t.txt", "later");
    assert_eq!(subjects(&repo.check().await), ["later"]);
}

#[tokio::test]
async fn a_squash_merged_pull_request_is_saved_by_its_head() {
    let repo = Repo::new();
    repo.git(&["switch", "-qc", "topic"]);
    repo.commit("t.txt", "one");
    let head = repo.commit("t.txt", "two");
    // Pushed, squashed, deleted and pruned before anything looked.
    assert_eq!(subjects(&repo.check().await).len(), 2);
    // An id that this clone does not have is no error, and text that is no id is not read.
    let known = [head, "f".repeat(40), "--all".to_owned()];
    assert!(repo.check_knowing(&known).await.is_empty());
}

#[tokio::test]
async fn a_repository_without_a_commit_is_read() {
    let dir = tempfile::tempdir().unwrap();
    git(dir.path(), &["init", "-q", "-b", "main"]);
    let of = || vec![("api".to_owned(), dir.path().to_path_buf())];
    assert!(check(of(), vec![], None).await.is_empty());
    std::fs::write(dir.path().join("draft"), "").unwrap();
    assert_eq!(files(&check(of(), vec![], None).await).len(), 1);
}

#[tokio::test]
async fn what_cannot_be_read_is_unknown_and_never_nothing() {
    let missing = tempfile::tempdir().unwrap();
    let gone = missing.path().join("not-there");
    let work = check(vec![("api".into(), gone)], vec![], None).await;
    assert_eq!(work, UnsavedWork::unknown(Why::GitFailed));

    // One broken repository makes the whole answer unknown.
    let (good, broken) = (Repo::new(), Repo::new());
    std::fs::write(broken.root().join(".git/index"), "no index").unwrap();
    let both = vec![
        ("good".to_owned(), good.root()),
        ("broken".to_owned(), broken.root()),
    ];
    let work = check(both, vec![], None).await;
    assert_eq!(work, UnsavedWork::unknown(Why::GitFailed));
    // So does an object that is missing where the commits are walked.
    let holed = Repo::new();
    let first = holed.commit("x", "x");
    holed.commit("y", "y");
    let object = holed.root().join(".git/objects");
    let object = object.join(&first[..2]).join(&first[2..]);
    std::fs::remove_file(object).unwrap();
    assert_eq!(holed.check().await, UnsavedWork::unknown(Why::GitFailed));
}

/// The paused clock leaps to the deadline while git still reads.
#[tokio::test(start_paused = true)]
async fn a_check_that_runs_out_of_time_is_unknown_and_never_nothing() {
    let repo = Repo::new();
    assert_eq!(repo.check().await, UnsavedWork::unknown(Why::TimedOut));
}

#[tokio::test]
async fn the_check_changes_nothing_in_the_index_or_a_worktree() {
    let repo = Repo::new();
    std::fs::write(repo.root().join("a.txt"), "changed").unwrap();
    // Same content, other time: a status that may lock would refresh the index.
    let ignore = repo.root().join(".gitignore");
    let text = std::fs::read(&ignore).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(1100));
    std::fs::write(&ignore, text).unwrap();
    let index = repo.root().join(".git/index");
    let seen = || {
        (
            std::fs::read(&index).unwrap(),
            std::fs::metadata(&index).unwrap().modified().unwrap(),
            std::fs::read(repo.root().join("a.txt")).unwrap(),
        )
    };
    let before = seen();
    assert!(!repo.check().await.is_empty());
    assert_eq!(seen(), before);
    let refs = repo.git(&["for-each-ref", "--format=%(refname)"]);
    let ours = refs
        .lines()
        .filter(|r| r.starts_with("refs/micold/saved/"))
        .count();
    assert_eq!(ours, 1, "{refs}");
}
