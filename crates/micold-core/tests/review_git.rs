//! Feature 482 (T013): the Changes view's git reads against real repositories (research R1, R7):
//! which files are listed under each toggle, what counts as uncommitted, renames and binary
//! files, and how the base is found. T028 adds one file's diff over each range (`GitCli::file_diff`).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use micold_core::review::base::{Base, BaseUnavailable, ReviewScope, Toggles};
use micold_core::review::changes::{ChangeKind, ChangeList, Content, Origin};
use micold_core::review::diff::{DiffLine, FileDiff, LineKind, LoadedDiff, SideLines};
use micold_core::review::RelPath;
use micold_core::workspaces::git::GitCli;

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .expect("git runs");
    assert!(out.status.success(), "git {args:?} failed: {out:?}");
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn write(dir: &Path, path: &str, text: &str) {
    let file = dir.join(path);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, text).unwrap();
}

fn commit_all(dir: &Path, message: &str) {
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-q", "-m", message]);
}

/// A repository on `main` with one commit, and a worktree `wt` on branch `feature` that has one
/// more commit changing `a.rs`.
struct Fixture {
    _dir: tempfile::TempDir,
    root: PathBuf,
    wt: PathBuf,
}

fn init(branch: &str) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("repo");
    fs::create_dir(&root).unwrap();
    git(&root, &["init", "-q", "-b", branch]);
    git(&root, &["config", "user.email", "t@t.test"]);
    git(&root, &["config", "user.name", "t"]);
    git(&root, &["config", "commit.gpgsign", "false"]);
    // The repository's own line-ending policy, not the machine's: a Windows runner's global
    // `core.autocrlf=true` normalises an LF → CRLF edit away before git diffs it, so the change the
    // line-ending test makes would not exist there (git agrees: it would not be committed either).
    git(&root, &["config", "core.autocrlf", "false"]);
    (dir, root)
}

fn fixture_on(branch: &str) -> Fixture {
    let (dir, root) = init(branch);
    write(&root, "a.rs", "fn a() {}\n");
    write(&root, "b.rs", "fn b() {}\n");
    write(&root, "old.rs", "one\ntwo\nthree\nfour\n");
    write(&root, ".gitignore", "*.log\n");
    commit_all(&root, "base");
    let wt = dir.path().join("wt");
    git(
        &root,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "feature",
            wt.to_str().unwrap(),
        ],
    );
    write(&wt, "a.rs", "fn a() { committed(); }\n");
    commit_all(&wt, "feature work");
    Fixture {
        _dir: dir,
        root,
        wt,
    }
}

fn fixture() -> Fixture {
    fixture_on("main")
}

fn on() -> Toggles {
    Toggles {
        committed: true,
        uncommitted: true,
    }
}

fn list(dir: &Path, scope: ReviewScope, toggles: Toggles) -> ChangeList {
    GitCli::new()
        .change_list(dir, scope, toggles)
        .expect("the list reads")
}

fn worktree_list(dir: &Path, toggles: Toggles) -> ChangeList {
    let base = GitCli::new().review_base(dir);
    list(dir, ReviewScope::Worktree { base }, toggles)
}

fn paths(list: &ChangeList) -> Vec<&str> {
    list.files.iter().map(|file| file.path.as_str()).collect()
}

fn row<'a>(list: &'a ChangeList, path: &str) -> &'a micold_core::review::changes::ChangedFile {
    list.files
        .iter()
        .find(|file| file.path.as_str() == path)
        .unwrap_or_else(|| panic!("{path} is listed"))
}

#[test]
fn the_base_is_the_merge_base_with_local_main() {
    let f = fixture();
    let main = git(&f.root, &["rev-parse", "main"]);
    assert_eq!(
        GitCli::new().review_base(&f.wt),
        Base::MergeBase {
            branch: "main".into(),
            commit: main
        },
        "without origin/HEAD, the base is the merge-base with local main"
    );
}

#[test]
fn origin_head_is_preferred_over_main_and_master_is_the_last_fallback() {
    let f = fixture();
    let tip = git(&f.root, &["rev-parse", "main"]);
    git(&f.root, &["update-ref", "refs/remotes/origin/trunk", &tip]);
    git(
        &f.root,
        &[
            "symbolic-ref",
            "refs/remotes/origin/HEAD",
            "refs/remotes/origin/trunk",
        ],
    );
    assert_eq!(
        GitCli::new().review_base(&f.wt),
        Base::MergeBase {
            branch: "origin/trunk".into(),
            commit: tip
        },
        "origin/HEAD's target is the default branch when it is set"
    );

    let m = fixture_on("master");
    let tip = git(&m.root, &["rev-parse", "master"]);
    assert_eq!(
        GitCli::new().review_base(&m.wt),
        Base::MergeBase {
            branch: "master".into(),
            commit: tip
        },
        "with neither origin/HEAD nor main, master"
    );
}

#[test]
fn no_default_branch_and_no_common_history_are_reported() {
    let f = fixture_on("trunk");
    assert_eq!(
        GitCli::new().review_base(&f.wt),
        Base::Unavailable(BaseUnavailable::NoDefaultBranch)
    );

    let g = fixture();
    git(&g.wt, &["checkout", "-q", "--orphan", "island"]);
    commit_all(&g.wt, "unrelated");
    assert_eq!(
        GitCli::new().review_base(&g.wt),
        Base::Unavailable(BaseUnavailable::NoCommonHistory)
    );
}

#[test]
fn committed_uncommitted_and_both_lists_follow_the_toggles() {
    let f = fixture();
    write(&f.wt, "b.rs", "fn b() { uncommitted(); }\n");

    let committed = worktree_list(
        &f.wt,
        Toggles {
            committed: true,
            uncommitted: false,
        },
    );
    assert_eq!(paths(&committed), ["a.rs"], "committed only (US1 s2)");
    assert_eq!(row(&committed, "a.rs").origin, Origin::Committed);

    let uncommitted = worktree_list(
        &f.wt,
        Toggles {
            committed: false,
            uncommitted: true,
        },
    );
    assert_eq!(paths(&uncommitted), ["b.rs"], "uncommitted only (US1 s2)");
    assert_eq!(row(&uncommitted, "b.rs").origin, Origin::Uncommitted);

    let both = worktree_list(&f.wt, on());
    assert_eq!(paths(&both), ["a.rs", "b.rs"], "both (US1 s1)");
    let a = row(&both, "a.rs");
    assert_eq!(
        (a.kind.clone(), a.added, a.removed),
        (ChangeKind::Modified, 1, 1)
    );

    let none = worktree_list(
        &f.wt,
        Toggles {
            committed: false,
            uncommitted: false,
        },
    );
    assert!(none.files.is_empty(), "both off lists nothing");
}

#[test]
fn a_file_changed_in_a_commit_and_on_disk_is_listed_once_with_the_combined_change() {
    let f = fixture();
    write(&f.wt, "a.rs", "fn a() { committed(); }\nfn more() {}\n");
    let both = worktree_list(&f.wt, on());
    assert_eq!(paths(&both), ["a.rs"], "listed once (US1 s3)");
    let a = row(&both, "a.rs");
    assert_eq!(a.origin, Origin::Both);
    assert_eq!(
        (a.added, a.removed),
        (2, 1),
        "counted from the base to the file on disk"
    );
}

#[test]
fn staged_unstaged_and_untracked_count_as_uncommitted_and_ignored_files_do_not() {
    let f = fixture();
    write(&f.wt, "b.rs", "fn b() { staged(); }\n");
    git(&f.wt, &["add", "b.rs"]);
    write(&f.wt, "old.rs", "one\ntwo\nthree\nfour\nfive\n");
    write(&f.wt, "notes dir/new é.md", "x\ny\n");
    write(&f.wt, "debug.log", "noise\n");
    let list = worktree_list(
        &f.wt,
        Toggles {
            committed: false,
            uncommitted: true,
        },
    );
    assert_eq!(
        paths(&list),
        ["b.rs", "notes dir/new é.md", "old.rs"],
        "FR-005"
    );
    let new = row(&list, "notes dir/new é.md");
    assert_eq!(
        (new.kind.clone(), new.added, new.removed),
        (ChangeKind::Untracked, 2, 0)
    );
}

#[test]
fn a_rename_and_a_binary_file_are_listed_with_their_kind() {
    let f = fixture();
    git(&f.wt, &["mv", "old.rs", "renamed.rs"]);
    fs::write(
        f.wt.join("logo.png"),
        [0x89u8, b'P', b'N', b'G', 0, 1, 2, 3],
    )
    .unwrap();
    commit_all(&f.wt, "rename and binary");
    let list = worktree_list(
        &f.wt,
        Toggles {
            committed: true,
            uncommitted: false,
        },
    );
    assert_eq!(paths(&list), ["a.rs", "logo.png", "renamed.rs"]);
    assert_eq!(
        row(&list, "renamed.rs").kind,
        ChangeKind::Renamed {
            from: micold_core::review::RelPath::from_native("old.rs").unwrap()
        }
    );
    let png = row(&list, "logo.png");
    assert_eq!(
        (png.kind.clone(), png.content),
        (ChangeKind::Added, Content::Binary)
    );
}

#[test]
fn the_default_entry_lists_only_the_roots_uncommitted_changes() {
    let f = fixture();
    write(&f.root, "a.md", "hello\n");
    write(&f.root, "b.rs", "fn b() { root(); }\n");
    let list = list(&f.root, ReviewScope::RootUncommitted, on());
    assert_eq!(
        paths(&list),
        ["a.md", "b.rs"],
        "the root's own uncommitted changes, nothing of the worktree's commit (US1 s9)"
    );
    assert_eq!(list.scope, ReviewScope::RootUncommitted);
}

// ---- one file's diff (T028) --------------------------------------------------------------------

const COMMITTED: Toggles = Toggles {
    committed: true,
    uncommitted: false,
};

const UNCOMMITTED: Toggles = Toggles {
    committed: false,
    uncommitted: true,
};

fn rel(path: &str) -> RelPath {
    RelPath::from_native(path).expect("relative path")
}

fn diff_of(
    dir: &Path,
    toggles: Toggles,
    path: &str,
    from: Option<&str>,
    force: bool,
) -> LoadedDiff {
    let base = GitCli::new().review_base(dir);
    let from = from.map(rel);
    GitCli::new()
        .file_diff(
            dir,
            &ReviewScope::Worktree { base },
            toggles,
            &rel(path),
            from.as_ref(),
            force,
        )
        .expect("the diff reads")
}

/// The changed lines of a text diff as `(kind, text)`, context left out.
fn changes(diff: &FileDiff) -> Vec<(LineKind, String)> {
    let FileDiff::Text(hunks) = diff else {
        panic!("expected a text diff, got {diff:?}");
    };
    hunks
        .iter()
        .flat_map(|hunk| &hunk.lines)
        .filter(|line| line.kind != LineKind::Context)
        .map(|line| (line.kind, line.text.clone()))
        .collect()
}

fn removed(text: &str) -> (LineKind, String) {
    (LineKind::Removed, text.into())
}

fn added(text: &str) -> (LineKind, String) {
    (LineKind::Added, text.into())
}

fn side(text: &str) -> Option<SideLines> {
    SideLines::from_bytes(text.as_bytes())
}

#[test]
fn a_files_diff_follows_the_committed_uncommitted_and_both_ranges() {
    let f = fixture();
    write(&f.wt, "a.rs", "fn a() { committed(); }\nfn more() {}\n");

    let committed = diff_of(&f.wt, COMMITTED, "a.rs", None, false);
    assert_eq!(
        changes(&committed.diff),
        [removed("fn a() {}"), added("fn a() { committed(); }")],
        "committed: base → HEAD"
    );
    assert_eq!(
        committed.old,
        side("fn a() {}\n"),
        "the base version's lines"
    );
    assert_eq!(
        committed.new,
        side("fn a() { committed(); }\n"),
        "HEAD's lines, not the disk's"
    );

    let uncommitted = diff_of(&f.wt, UNCOMMITTED, "a.rs", None, false);
    assert_eq!(
        changes(&uncommitted.diff),
        [added("fn more() {}")],
        "uncommitted: HEAD → the file on disk"
    );

    let both = diff_of(&f.wt, on(), "a.rs", None, false);
    assert_eq!(
        changes(&both.diff),
        [
            removed("fn a() {}"),
            added("fn a() { committed(); }"),
            added("fn more() {}")
        ],
        "both: the combined change from the base to the file on disk (US1 s3)"
    );
    assert_eq!(both.new, side("fn a() { committed(); }\nfn more() {}\n"));
}

#[test]
fn a_renamed_files_diff_compares_it_with_its_old_path() {
    let f = fixture();
    git(&f.wt, &["mv", "old.rs", "renamed.rs"]);
    write(&f.wt, "renamed.rs", "one\nTWO\nthree\nfour\n");
    commit_all(&f.wt, "rename with an edit");
    let diff = diff_of(&f.wt, COMMITTED, "renamed.rs", Some("old.rs"), false);
    assert_eq!(
        changes(&diff.diff),
        [removed("two"), added("TWO")],
        "only the edited line changes, not the whole file as added"
    );
    assert_eq!(
        diff.old,
        side("one\ntwo\nthree\nfour\n"),
        "the old path's lines"
    );
}

#[test]
fn a_deleted_file_is_all_removed_and_an_untracked_one_all_added() {
    let f = fixture();
    git(&f.wt, &["rm", "-q", "old.rs"]);
    commit_all(&f.wt, "delete");
    let deleted = diff_of(&f.wt, COMMITTED, "old.rs", None, false);
    assert_eq!(
        changes(&deleted.diff),
        [
            removed("one"),
            removed("two"),
            removed("three"),
            removed("four")
        ]
    );
    assert_eq!(deleted.new, None, "a deleted file has no new version");

    write(&f.wt, "notes/new.txt", "x\ny\n");
    let untracked = diff_of(&f.wt, UNCOMMITTED, "notes/new.txt", None, false);
    let FileDiff::Text(hunks) = &untracked.diff else {
        panic!("text, got {:?}", untracked.diff);
    };
    assert_eq!(
        hunks[0].lines,
        vec![
            DiffLine {
                kind: LineKind::Added,
                old: None,
                new: Some(1),
                text: "x".into()
            },
            DiffLine {
                kind: LineKind::Added,
                old: None,
                new: Some(2),
                text: "y".into()
            },
        ],
        "an untracked file is read from disk, every line added"
    );
    assert_eq!(untracked.new, side("x\ny\n"));
    assert_eq!(untracked.old, None);
    let both = diff_of(&f.wt, on(), "notes/new.txt", None, false);
    assert_eq!(
        changes(&both.diff),
        [added("x"), added("y")],
        "and under both toggles"
    );
}

#[test]
fn a_binary_files_diff_is_binary() {
    let f = fixture();
    fs::write(f.wt.join("logo.png"), [0x89u8, b'P', b'N', b'G', 0, 1, 2]).unwrap();
    commit_all(&f.wt, "binary");
    assert_eq!(
        diff_of(&f.wt, COMMITTED, "logo.png", None, false).diff,
        FileDiff::Binary
    );
    fs::write(f.wt.join("blob.bin"), [1u8, 0, 2]).unwrap();
    assert_eq!(
        diff_of(&f.wt, UNCOMMITTED, "blob.bin", None, false).diff,
        FileDiff::Binary,
        "an untracked binary file too"
    );
}

#[test]
fn a_line_ending_change_on_one_line_is_one_removed_added_pair() {
    let f = fixture();
    write(&f.wt, "old.rs", "one\ntwo\r\nthree\nfour\n");
    let diff = diff_of(&f.wt, UNCOMMITTED, "old.rs", None, false);
    assert_eq!(
        changes(&diff.diff),
        [removed("two"), added("two")],
        "LF → CRLF on one line: that line only, with no `\\r` in its text"
    );
}

#[test]
fn a_six_thousand_line_file_is_too_large_unless_forced() {
    let f = fixture();
    let body: String = (1..=6_000).map(|n| format!("line {n}\n")).collect();
    write(&f.wt, "big.txt", &body);
    commit_all(&f.wt, "big");
    assert_eq!(
        diff_of(&f.wt, COMMITTED, "big.txt", None, false).diff,
        FileDiff::TooLarge {
            added: 6_000,
            removed: 0
        },
        "over 5,000 changed lines the diff waits for Show diff (R8, US1 s7)"
    );
    let forced = diff_of(&f.wt, COMMITTED, "big.txt", None, true);
    assert_eq!(
        changes(&forced.diff).len(),
        6_000,
        "Show diff reads it whole"
    );
}

/// Review A M2 F1: a path is a literal, never a pathspec pattern: `a[1].rs` shows its own diff, not
/// `a1.rs`'s too.
#[test]
fn a_path_with_glob_characters_is_read_literally() {
    let f = fixture();
    write(&f.wt, "a1.rs", "one\n");
    write(&f.wt, "a[1].rs", "one\n");
    commit_all(&f.wt, "both");
    write(&f.wt, "a1.rs", "two\n");
    write(&f.wt, "a[1].rs", "three\n");
    let diff = diff_of(&f.wt, UNCOMMITTED, "a[1].rs", None, false);
    assert_eq!(changes(&diff.diff), [removed("one"), added("three")]);
}

/// Review A M2 F3: an untracked symlink is diffed as git stores it — its target path — never by
/// reading through it.
#[cfg(unix)]
#[test]
fn an_untracked_symlink_shows_its_target_not_the_file_it_points_to() {
    let f = fixture();
    let outside = tempfile::tempdir().expect("temp dir");
    let secret = outside.path().join("secret.txt");
    fs::write(&secret, "do not show\n").expect("write");
    std::os::unix::fs::symlink(&secret, f.wt.join("link")).expect("symlink");
    let diff = diff_of(&f.wt, UNCOMMITTED, "link", None, false);
    let target = secret.to_str().expect("utf-8 temp path");
    assert_eq!(changes(&diff.diff), [added(target)]);
}

/// Review A M2 F2: an untracked file over the byte limit still reports its line count.
#[test]
fn an_untracked_file_over_the_byte_limit_reports_its_lines() {
    let f = fixture();
    let line = "x".repeat(999);
    let text: String = (0..2_200).map(|_| format!("{line}\n")).collect();
    write(&f.wt, "huge.txt", &text);
    let diff = diff_of(&f.wt, UNCOMMITTED, "huge.txt", None, false);
    assert_eq!(
        diff.diff,
        FileDiff::TooLarge {
            added: 2_200,
            removed: 0
        }
    );
}

#[test]
fn an_ignored_path_is_reported_and_a_tracked_one_is_not() {
    let f = fixture();
    write(&f.wt, "debug.log", "noise\n");
    write(&f.wt, "kept.log", "tracked\n");
    git(&f.wt, &["add", "-f", "kept.log"]);
    let paths = [
        f.wt.join("debug.log"),
        f.wt.join("a.rs"),
        f.wt.join("kept.log"),
    ];
    let ignored = GitCli::new()
        .ignored(&f.wt, &paths)
        .expect("check-ignore runs");
    assert_eq!(
        ignored.into_iter().collect::<Vec<_>>(),
        vec![f.wt.join("debug.log")],
        "only the untracked *.log is ignored"
    );
    assert!(GitCli::new()
        .ignored(&f.wt, &[f.wt.join("a.rs")])
        .expect("nothing ignored is not an error")
        .is_empty());
}

#[test]
fn a_worktree_has_its_own_git_dir_and_the_common_one() {
    let f = fixture();
    let canon = |p: PathBuf| fs::canonicalize(p).expect("exists");
    let dirs: Vec<PathBuf> = GitCli::new()
        .git_dirs(&f.wt)
        .expect("rev-parse runs")
        .into_iter()
        .map(canon)
        .collect();
    assert_eq!(
        dirs,
        vec![
            canon(f.root.join(".git/worktrees/wt")),
            canon(f.root.join(".git"))
        ]
    );
    let root_dirs: Vec<PathBuf> = GitCli::new()
        .git_dirs(&f.root)
        .expect("rev-parse runs")
        .into_iter()
        .map(canon)
        .collect();
    assert_eq!(
        root_dirs,
        vec![canon(f.root.join(".git"))],
        "the main worktree's are one"
    );
}

/// Feature 1149 (G1): the branch checked out, and whether a commit is in the repository.
#[test]
fn the_checked_out_branch_is_named_and_a_detached_head_has_none() {
    let f = fixture();
    let cli = GitCli::new();
    assert_eq!(cli.checked_out_branch(&f.wt).as_deref(), Some("feature"));
    assert_eq!(cli.checked_out_branch(&f.root).as_deref(), Some("main"));
    let head = git(&f.wt, &["rev-parse", "HEAD"]);
    git(&f.wt, &["checkout", "-q", "--detach", &head]);
    assert_eq!(cli.checked_out_branch(&f.wt), None);
    assert_eq!(
        cli.checked_out_branch(&f.root.join("missing")),
        None,
        "a git failure is None"
    );
}

#[test]
fn has_commit_tells_present_from_missing_and_never_runs_git_for_a_bad_id() {
    let f = fixture();
    let cli = GitCli::new();
    let head = git(&f.wt, &["rev-parse", "HEAD"]);
    assert!(cli.has_commit(&f.wt, &head));
    assert!(cli.has_commit(&f.wt, &head.to_ascii_uppercase()));
    assert!(!cli.has_commit(&f.wt, &"1".repeat(40)), "absent");
    assert!(!cli.has_commit(&f.wt, "HEAD"), "not an id");
    assert!(!cli.has_commit(&f.wt, &head[..39]), "39 digits");
    assert!(!cli.has_commit(&f.wt, &format!("{head}0")), "41 digits");
    // A directory that is no repository would make git fail: a bad id never gets that far.
    assert!(!cli.has_commit(&f.root.join("missing"), "--help"));
}

// ---- the whole change and its change ids (feature 1271, T010, contracts/marks-wire.md § G2) -----

use micold_core::review::marks::{ChangeId, WholeChange, WholeFile};
use micold_core::workspaces::git::{FakeGit, Git};

fn whole(dir: &Path, scope: &ReviewScope) -> WholeChange {
    GitCli::new()
        .whole_change(dir, scope)
        .expect("the whole change reads")
}

fn worktree_whole(dir: &Path) -> WholeChange {
    let base = GitCli::new().review_base(dir);
    whole(dir, &ReviewScope::Worktree { base })
}

fn whole_file<'a>(change: &'a WholeChange, path: &str) -> &'a WholeFile {
    change
        .files
        .get(&rel(path))
        .unwrap_or_else(|| panic!("{path} is in the whole change"))
}

fn id_of(change: &WholeChange, path: &str) -> ChangeId {
    whole_file(change, path)
        .id
        .unwrap_or_else(|| panic!("{path} has a change id"))
}

#[test]
fn the_whole_change_gives_each_file_its_origin_and_an_id() {
    let f = fixture();
    write(&f.wt, "old.rs", "one\ntwo\nthree\nfour\nfive\n");
    commit_all(&f.wt, "old.rs committed");
    write(&f.wt, "old.rs", "one\ntwo\nthree\nfour\nfive\nsix\n");
    write(&f.wt, "b.rs", "fn b() { uncommitted(); }\n");
    let change = worktree_whole(&f.wt);
    let paths: Vec<&str> = change.files.keys().map(RelPath::as_str).collect();
    assert_eq!(paths, ["a.rs", "b.rs", "old.rs"]);
    assert_eq!(whole_file(&change, "a.rs").origin, Origin::Committed);
    assert_eq!(whole_file(&change, "b.rs").origin, Origin::Uncommitted);
    assert_eq!(whole_file(&change, "old.rs").origin, Origin::Both);
    assert!(change.files.values().all(|file| file.id.is_some()));
    assert_eq!(whole_file(&change, "b.rs").kind, ChangeKind::Modified);
}

#[test]
fn an_untracked_file_is_an_added_uncommitted_file_with_an_id() {
    let f = fixture();
    write(&f.wt, "new.rs", "fn new() {}\n");
    write(&f.wt, "skip.log", "ignored\n");
    let change = worktree_whole(&f.wt);
    let new = whole_file(&change, "new.rs");
    assert_eq!(new.kind, ChangeKind::Added, "digested as git's added file");
    assert_eq!(new.origin, Origin::Uncommitted);
    assert!(new.id.is_some());
    assert!(
        !change.files.contains_key(&rel("skip.log")),
        "an ignored file is not part of the change"
    );
}

#[test]
fn a_renamed_file_is_keyed_by_its_new_path_and_its_old_path_is_in_the_id() {
    let f = fixture();
    git(&f.wt, &["mv", "old.rs", "new.rs"]);
    let moved = worktree_whole(&f.wt);
    assert_eq!(
        whole_file(&moved, "new.rs").kind,
        ChangeKind::Renamed {
            from: rel("old.rs")
        }
    );
    assert!(!moved.files.contains_key(&rel("old.rs")));
    git(&f.wt, &["mv", "new.rs", "old.rs"]);
    git(&f.wt, &["mv", "b.rs", "new.rs"]);
    write(&f.wt, "new.rs", "one\ntwo\nthree\nfour\n");
    git(&f.wt, &["add", "-A"]);
    let other = worktree_whole(&f.wt);
    assert_ne!(
        whole_file(&other, "new.rs").id,
        whole_file(&moved, "new.rs").id,
        "the same bytes moved from another path are another change"
    );
}

#[cfg(unix)]
#[test]
fn a_mode_only_change_has_an_id_of_its_own() {
    use std::os::unix::fs::PermissionsExt;
    let f = fixture();
    let before = worktree_whole(&f.wt);
    assert!(!before.files.contains_key(&rel("b.rs")));
    fs::set_permissions(f.wt.join("b.rs"), fs::Permissions::from_mode(0o755)).unwrap();
    let change = worktree_whole(&f.wt);
    assert_eq!(whole_file(&change, "b.rs").kind, ChangeKind::ModeOnly);
    assert!(whole_file(&change, "b.rs").id.is_some());
}

#[test]
fn a_binary_files_id_follows_its_bytes() {
    let f = fixture();
    fs::write(f.wt.join("bin.dat"), b"\x00\x01\x02").unwrap();
    commit_all(&f.wt, "binary");
    let first = id_of(&worktree_whole(&f.wt), "bin.dat");
    fs::write(f.wt.join("bin.dat"), b"\x00\x01\x03").unwrap();
    let changed = id_of(&worktree_whole(&f.wt), "bin.dat");
    assert_ne!(first, changed, "one byte more or less is another change");
    fs::write(f.wt.join("bin.dat"), b"\x00\x01\x02").unwrap();
    assert_eq!(id_of(&worktree_whole(&f.wt), "bin.dat"), first);
}

#[test]
fn the_default_entry_and_a_worktree_without_a_base_are_read_over_head() {
    let f = fixture();
    write(&f.root, "b.rs", "fn b() { root(); }\n");
    write(&f.root, "c.md", "new\n");
    let root = whole(&f.root, &ReviewScope::RootUncommitted);
    let paths: Vec<&str> = root.files.keys().map(RelPath::as_str).collect();
    assert_eq!(paths, ["b.rs", "c.md"], "the root's own uncommitted change");
    assert!(root
        .files
        .values()
        .all(|file| file.origin == Origin::Uncommitted));

    let trunk = fixture_on("trunk");
    let base = GitCli::new().review_base(&trunk.wt);
    assert_eq!(
        base,
        Base::Unavailable(BaseUnavailable::NoDefaultBranch),
        "no main or master"
    );
    write(&trunk.wt, "b.rs", "fn b() { wt(); }\n");
    let change = whole(&trunk.wt, &ReviewScope::Worktree { base });
    let paths: Vec<&str> = change.files.keys().map(RelPath::as_str).collect();
    assert_eq!(
        paths,
        ["b.rs"],
        "the committed a.rs has nothing to be compared with"
    );
    assert_eq!(whole_file(&change, "b.rs").origin, Origin::Uncommitted);
}

#[test]
fn committing_an_uncommitted_change_unaltered_keeps_its_id() {
    let f = fixture();
    write(&f.wt, "b.rs", "fn b() { reviewed(); }\n");
    let before = worktree_whole(&f.wt);
    assert_eq!(whole_file(&before, "b.rs").origin, Origin::Uncommitted);
    commit_all(&f.wt, "b.rs as reviewed");
    let after = worktree_whole(&f.wt);
    assert_eq!(whole_file(&after, "b.rs").origin, Origin::Committed);
    assert_eq!(
        id_of(&after, "b.rs"),
        id_of(&before, "b.rs"),
        "committing does not alter the change against the base (US2 s5)"
    );
    assert_eq!(
        id_of(&after, "a.rs"),
        id_of(&before, "a.rs"),
        "another file's commit leaves a.rs's id alone (US2 s4)"
    );
}

#[test]
fn a_new_file_keeps_its_id_from_untracked_to_staged_to_committed() {
    let f = fixture();
    write(&f.wt, "new.rs", "fn new() {}\n");
    let untracked = id_of(&worktree_whole(&f.wt), "new.rs");
    git(&f.wt, &["add", "new.rs"]);
    let staged = id_of(&worktree_whole(&f.wt), "new.rs");
    assert_eq!(staged, untracked, "git add keeps the id (research R1)");
    git(&f.wt, &["commit", "-q", "-m", "new"]);
    let committed = worktree_whole(&f.wt);
    assert_eq!(id_of(&committed, "new.rs"), untracked, "and so does commit");
    assert_eq!(whole_file(&committed, "new.rs").origin, Origin::Committed);
}

// Windows refuses `"` in a file name, so no such path can reach `hash-object` there.
#[cfg(unix)]
#[test]
fn a_path_starting_with_a_quote_is_hashed_and_keeps_its_id_when_staged() {
    // Review A M1 F1: `hash-object --stdin-paths` C-unquotes a line starting with `"`.
    let f = fixture();
    write(&f.wt, "\"n\".md", "quoted\n");
    write(&f.wt, "plain.rs", "fn plain() {}\n");
    let untracked = worktree_whole(&f.wt);
    let id = id_of(&untracked, "\"n\".md");
    assert!(
        whole_file(&untracked, "plain.rs").id.is_some(),
        "the run did not fail"
    );
    git(&f.wt, &["add", "--", "\"n\".md"]);
    assert_eq!(
        id_of(&worktree_whole(&f.wt), "\"n\".md"),
        id,
        "the id is git's"
    );
}

#[cfg(unix)]
#[test]
fn an_untracked_executable_keeps_its_id_when_staged_without_file_mode() {
    // Review A M1 F2: with `core.fileMode=false`, `git add` records 100644.
    use std::os::unix::fs::PermissionsExt;
    let f = fixture();
    git(&f.wt, &["config", "core.fileMode", "false"]);
    write(&f.wt, "run.sh", "echo run\n");
    let full = f.wt.join("run.sh");
    std::fs::set_permissions(&full, std::fs::Permissions::from_mode(0o755)).unwrap();
    let untracked = id_of(&worktree_whole(&f.wt), "run.sh");
    git(&f.wt, &["add", "run.sh"]);
    let staged = id_of(&worktree_whole(&f.wt), "run.sh");
    assert_eq!(staged, untracked, "git add keeps the id (research R1)");
}

#[test]
fn a_reverted_and_redone_change_gets_the_same_id() {
    let f = fixture();
    write(&f.wt, "b.rs", "fn b() { first(); }\n");
    let first = id_of(&worktree_whole(&f.wt), "b.rs");
    write(&f.wt, "b.rs", "fn b() { second(); }\n");
    assert_ne!(
        id_of(&worktree_whole(&f.wt), "b.rs"),
        first,
        "an altered change is another change (US2 s1)"
    );
    write(&f.wt, "b.rs", "fn b() {}\n");
    assert!(
        !worktree_whole(&f.wt).files.contains_key(&rel("b.rs")),
        "reverted: the file leaves the change"
    );
    write(&f.wt, "b.rs", "fn b() { first(); }\n");
    assert_eq!(
        id_of(&worktree_whole(&f.wt), "b.rs"),
        first,
        "the same change again is the same id (US2 s3, s6)"
    );
}

#[test]
fn the_whole_change_does_not_follow_the_toggles() {
    let f = fixture();
    write(&f.wt, "b.rs", "fn b() { uncommitted(); }\n");
    let change = worktree_whole(&f.wt);
    let ids = |change: &WholeChange| -> Vec<(String, Option<ChangeId>)> {
        change
            .files
            .values()
            .map(|file| (file.path.to_string(), file.id))
            .collect()
    };
    for toggles in [on(), COMMITTED, UNCOMMITTED] {
        let shown = worktree_list(&f.wt, toggles);
        assert!(shown.files.len() < change.files.len() || toggles == on());
        assert_eq!(
            ids(&worktree_whole(&f.wt)),
            ids(&change),
            "the same whole change whatever {toggles:?} the list shows (FR-005)"
        );
    }
    let listed = worktree_list(&f.wt, on());
    let both: Vec<&str> = paths(&listed);
    let whole_paths: Vec<&str> = change.files.keys().map(RelPath::as_str).collect();
    assert_eq!(whole_paths, both, "both kinds: the same files as the list");
}

#[test]
fn a_fake_git_answers_its_scripted_whole_change() {
    let mut change = WholeChange::default();
    change.files.insert(
        rel("a.rs"),
        WholeFile {
            path: rel("a.rs"),
            kind: ChangeKind::Modified,
            origin: Origin::Uncommitted,
            id: ChangeId::parse(&"ab".repeat(20)),
        },
    );
    let fake = FakeGit::new().with_whole_change("/wt", change.clone());
    let scope = ReviewScope::RootUncommitted;
    assert_eq!(fake.whole_change(Path::new("/wt"), &scope).unwrap(), change);
    assert_eq!(
        fake.whole_change(Path::new("/other"), &scope).unwrap(),
        WholeChange::default()
    );
}

// Feature 1275 (T003, contracts/core-api.md I1a, I3–I7): each row's change identity (FR-001a).

use micold_core::review::changes::{ChangeIdentity, ChangedFile, VersionId};

fn sides(file: &ChangedFile) -> (&VersionId, &VersionId) {
    match &file.identity {
        ChangeIdentity::Sides { old, new, .. } => (old, new),
        other => panic!("{}: sides expected, got {other:?}", file.path),
    }
}

#[test]
fn listed_ids_are_full_length() {
    let f = fixture();
    write(&f.wt, "b.rs", "fn b() { uncommitted(); }\n");
    write(&f.wt, "new.rs", "fn new() {}\n");
    let full = git(&f.wt, &["rev-parse", "HEAD"]).len();
    for list in [worktree_list(&f.wt, on()), worktree_list(&f.wt, COMMITTED)] {
        for file in &list.files {
            let (old, new) = sides(file);
            for id in [old, new] {
                if let VersionId::Object(id) = id {
                    assert_eq!(id.len(), full, "{}: {id} is abbreviated", file.path);
                }
            }
        }
    }
}

#[test]
fn a_committed_range_takes_both_ids_from_git() {
    let f = fixture();
    let list = worktree_list(&f.wt, COMMITTED);
    let a = row(&list, "a.rs");
    let blob = |rev: &str| git(&f.wt, &["rev-parse", &format!("{rev}:a.rs")]);
    assert_eq!(
        a.identity,
        ChangeIdentity::Sides {
            old: VersionId::Object(blob("main")),
            new: VersionId::Object(blob("HEAD")),
            modes: [0o100644, 0o100644],
        }
    );
}

#[test]
fn an_edit_that_keeps_the_counts_changes_the_identity_and_editing_back_restores_it() {
    let f = fixture();
    let read = || row(&worktree_list(&f.wt, UNCOMMITTED), "b.rs").clone();
    write(&f.wt, "b.rs", "fn b() { x(); }\n");
    let first = read();
    let (_, new) = sides(&first);
    assert!(matches!(new, VersionId::Object(_)), "hashed: {new:?}");

    write(&f.wt, "b.rs", "fn b() { y(); }\n");
    let again = read();
    assert_eq!((again.added, again.removed), (first.added, first.removed));
    assert_ne!(
        again.identity, first.identity,
        "same counts, new content (US1 AS12)"
    );

    write(&f.wt, "b.rs", "fn b() { x(); }\n");
    assert_eq!(read().identity, first.identity, "edited back (US1 AS4)");

    git(&f.wt, &["add", "b.rs"]);
    assert_eq!(
        read().identity,
        first.identity,
        "a stat-clean file's listed id equals the same content hashed"
    );
}

#[test]
fn an_untracked_file_is_hashed_and_one_over_the_limit_is_known_by_size_and_time() {
    let f = fixture();
    write(&f.wt, "new.rs", "fn new() {}\n");
    let huge =
        "x".repeat(usize::try_from(micold_core::review::limits::MAX_VERSION_BYTES).unwrap() + 1);
    write(&f.wt, "huge.txt", &huge);
    let list = worktree_list(&f.wt, UNCOMMITTED);
    let hashed = git(&f.wt, &["hash-object", "new.rs"]);
    assert_eq!(
        row(&list, "new.rs").identity,
        ChangeIdentity::Sides {
            old: VersionId::Absent,
            new: VersionId::Object(hashed),
            modes: [0, 0],
        }
    );
    let before = row(&list, "huge.txt").clone();
    assert!(
        matches!(sides(&before).1, VersionId::Stat { bytes, .. } if *bytes == huge.len() as u64),
        "{before:?}"
    );

    let file = fs::File::options()
        .write(true)
        .open(f.wt.join("huge.txt"))
        .unwrap();
    file.set_modified(
        std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000),
    )
    .unwrap();
    let after = worktree_list(&f.wt, UNCOMMITTED);
    assert_ne!(
        row(&after, "huge.txt").identity,
        before.identity,
        "a touch changes an over-limit file's identity (Edge: Large files)"
    );
}

/// I6: run in a child process of this test binary with `GIT_TRACE` set, so no other test's git
/// writes to the trace.
#[test]
fn one_list_read_runs_at_most_one_hash_object() {
    const CHILD: &str = "MICOLD_TEST_HASH_OBJECT_CHILD";
    if std::env::var_os(CHILD).is_some() {
        let f = fixture();
        write(&f.wt, "a.rs", "fn a() { edited(); }\n");
        write(&f.wt, "b.rs", "fn b() { edited(); }\n");
        write(&f.wt, "new.rs", "fn new() {}\n");
        write(&f.wt, "new2.rs", "fn new2() {}\n");
        let list = worktree_list(&f.wt, on());
        assert_eq!(list.files.len(), 4);
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let trace = dir.path().join("trace");
    let out = Command::new(std::env::current_exe().unwrap())
        .args(["one_list_read_runs_at_most_one_hash_object", "--exact"])
        .env(CHILD, "1")
        .env("GIT_TRACE", &trace)
        .output()
        .unwrap();
    assert!(out.status.success(), "child failed: {out:?}");
    let trace = fs::read_to_string(&trace).unwrap();
    assert!(
        trace.contains("rev-parse"),
        "the child ran git under the trace"
    );
    let runs = trace
        .lines()
        .filter(|line| line.contains("built-in: git hash-object"))
        .count();
    assert_eq!(
        runs, 1,
        "four unhashed new sides, one hash-object:\n{trace}"
    );
}

#[test]
fn a_list_read_of_some_paths_gives_exactly_their_rows() {
    let f = fixture();
    write(&f.wt, "b.rs", "fn b() { edited(); }\n");
    write(&f.wt, "new.rs", "fn new() {}\n");
    git(&f.wt, &["mv", "old.rs", "renamed.rs"]);
    let cli = GitCli::new();
    for toggles in [on(), UNCOMMITTED, COMMITTED] {
        let scope = ReviewScope::Worktree {
            base: cli.review_base(&f.wt),
        };
        let all = list(&f.wt, scope.clone(), toggles);
        let of = |paths: &[&str]| {
            let paths: Vec<RelPath> = paths.iter().map(|p| rel(p)).collect();
            cli.change_list_of(&f.wt, scope.clone(), toggles, &paths)
                .expect("the list reads")
                .files
        };
        for path in ["a.rs", "b.rs", "new.rs"] {
            let expected: Vec<ChangedFile> = all
                .files
                .iter()
                .filter(|file| file.path.as_str() == path)
                .cloned()
                .collect();
            assert_eq!(of(&[path]), expected, "{path} under {toggles:?}");
        }
        let renamed: Vec<ChangedFile> = all
            .files
            .iter()
            .filter(|file| file.path.as_str() == "renamed.rs")
            .cloned()
            .collect();
        assert_eq!(
            of(&["renamed.rs", "old.rs"]),
            renamed,
            "rename under {toggles:?}"
        );
        assert!(of(&["c.rs"]).is_empty(), "no change, no row");
    }
}

// Feature 1275 M1 review A round 1 (F3–F6): rows the hash cannot cover get their own identity.

/// F3: one path git cannot hash (a required clean filter that fails) leaves the others hashed.
#[test]
fn a_file_git_fails_to_hash_falls_back_alone() {
    let f = fixture();
    git(&f.wt, &["config", "filter.boom.clean", "false"]);
    git(&f.wt, &["config", "filter.boom.required", "true"]);
    write(&f.wt, ".gitattributes", "bad.txt filter=boom\n");
    write(&f.wt, "bad.txt", "bad\n");
    write(&f.wt, "new.rs", "fn new() {}\n");
    let list = worktree_list(&f.wt, UNCOMMITTED);
    let hashed = git(&f.wt, &["hash-object", "new.rs"]);
    assert_eq!(
        sides(row(&list, "new.rs")).1,
        &VersionId::Object(hashed),
        "the hashable file keeps its id"
    );
    assert!(
        matches!(sides(row(&list, "bad.txt")).1, VersionId::Stat { .. }),
        "{:?}",
        row(&list, "bad.txt")
    );
}

/// F4: `hash-object --stdin-paths` C-unquotes a line that starts with `"` and drops a trailing
/// CR; such a path goes C-quoted (#1271's quoting), so it gets its own id, never another file's.
#[cfg(unix)]
#[test]
fn a_path_git_would_unquote_or_trim_gets_its_own_id() {
    let f = fixture();
    write(&f.wt, "q", "plain\n");
    write(&f.wt, "\"q\"", "quoted\n");
    write(&f.wt, "cr\r", "carriage\n");
    write(&f.wt, "new\nline", "newline\n");
    let list = worktree_list(&f.wt, UNCOMMITTED);
    for path in ["q", "\"q\"", "cr\r", "new\nline"] {
        let hashed = git(&f.wt, &["hash-object", "--", path]);
        assert_eq!(
            sides(row(&list, path)).1,
            &VersionId::Object(hashed),
            "{path:?}"
        );
    }
    assert_ne!(sides(row(&list, "q")).1, sides(row(&list, "\"q\"")).1);
}

/// F5: a submodule's working-tree side is its checked-out commit, so moving it is a new identity
/// even when the counts stay the same.
#[test]
fn a_submodules_new_side_is_its_checked_out_commit() {
    let (dir, root) = init("main");
    let sub = dir.path().join("sub");
    fs::create_dir(&sub).unwrap();
    git(&sub, &["init", "-q", "-b", "main"]);
    git(&sub, &["config", "user.email", "t@t.test"]);
    git(&sub, &["config", "user.name", "t"]);
    git(&sub, &["config", "commit.gpgsign", "false"]);
    write(&sub, "f", "1\n");
    commit_all(&sub, "one");
    write(&root, "x", "x\n");
    commit_all(&root, "x");
    git(
        &root,
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            "-q",
            sub.to_str().unwrap(),
            "sub",
        ],
    );
    commit_all(&root, "sub");
    let checkout = root.join("sub");
    git(&checkout, &["config", "user.email", "t@t.test"]);
    git(&checkout, &["config", "user.name", "t"]);
    git(&checkout, &["config", "commit.gpgsign", "false"]);
    let mut seen = Vec::new();
    for text in ["2\n", "3\n"] {
        write(&checkout, "f", text);
        commit_all(&checkout, text.trim());
        let head = git(&checkout, &["rev-parse", "HEAD"]);
        let list = worktree_list(&root, UNCOMMITTED);
        let moved = row(&list, "sub").clone();
        assert_eq!(sides(&moved).1, &VersionId::Object(head), "{moved:?}");
        seen.push(moved);
    }
    assert_eq!(
        (seen[0].added, seen[0].removed),
        (seen[1].added, seen[1].removed)
    );
    assert_ne!(seen[0].identity, seen[1].identity);
}

/// F6: a mode change alone (same content, same counts) is a new identity.
#[cfg(unix)]
#[test]
fn a_mode_change_alone_changes_the_identity() {
    use std::os::unix::fs::PermissionsExt;
    let f = fixture();
    write(&f.wt, "b.rs", "fn b() { edited(); }\n");
    let before = row(&worktree_list(&f.wt, UNCOMMITTED), "b.rs").clone();
    fs::set_permissions(f.wt.join("b.rs"), fs::Permissions::from_mode(0o755)).unwrap();
    let after = row(&worktree_list(&f.wt, UNCOMMITTED), "b.rs").clone();
    assert_eq!((before.added, before.removed), (after.added, after.removed));
    assert_ne!(before.identity, after.identity, "{before:?} {after:?}");
}

/// Feature 1504 (L7): the subject of the branch's own latest commit, and none whenever there is
/// no branch, no base or no commit of its own.
#[test]
fn the_own_commit_subject_is_the_branchs_latest_commit_the_default_branch_lacks() {
    let f = fixture();
    let cli = GitCli::new();
    write(&f.wt, "b.rs", "fn b() { later(); }\n");
    commit_all(
        &f.wt,
        "fix(overview): wrap long titles\n\nThe body is not the subject.",
    );
    assert_eq!(
        cli.own_commit_subject(&f.wt).as_deref(),
        Some("fix(overview): wrap long titles")
    );
    assert_eq!(
        cli.own_commit_subject(&f.root),
        None,
        "main has none of its own"
    );

    let fresh = f.root.parent().unwrap().join("fresh");
    git(
        &f.root,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "fresh",
            fresh.to_str().unwrap(),
        ],
    );
    assert_eq!(cli.own_commit_subject(&fresh), None, "a fresh branch");

    let head = git(&f.wt, &["rev-parse", "HEAD"]);
    git(&f.wt, &["checkout", "-q", "--detach", &head]);
    assert_eq!(cli.own_commit_subject(&f.wt), None, "a detached HEAD");
}

/// Feature 1504 (L7, review A F1): syncing the branch with `main` makes a merge commit the latest
/// one main lacks; the title skips it and stays the branch's own work.
#[test]
fn a_merge_from_the_default_branch_is_not_the_own_commit_subject() {
    let f = fixture();
    let cli = GitCli::new();
    write(&f.root, "old.rs", "one\ntwo\nthree\nfour\nfive\n");
    commit_all(&f.root, "main moves on");
    git(
        &f.wt,
        &[
            "merge",
            "-q",
            "--no-ff",
            "--no-edit",
            "-m",
            "Merge branch 'main' into feature",
            "main",
        ],
    );
    assert_eq!(
        cli.own_commit_subject(&f.wt).as_deref(),
        Some("feature work")
    );
}

#[test]
fn without_a_default_branch_or_a_repository_there_is_no_own_commit_subject() {
    let f = fixture_on("trunk");
    let cli = GitCli::new();
    assert_eq!(cli.own_commit_subject(&f.wt), None, "no default branch");
    let plain = tempfile::tempdir().unwrap();
    assert_eq!(
        cli.own_commit_subject(plain.path()),
        None,
        "not a repository"
    );
}
