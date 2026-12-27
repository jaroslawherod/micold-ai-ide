//! The bounds of what a worker's daemon says is unsaved (#2915 FR-018, data-model `UnsavedWork`).

use micold_core::platform::protocol::messages::LossCommit;
use micold_core::workspaces::unsaved::{
    FileState, ReadState, RepositoryUnsaved, UnsavedFile, UnsavedWork, Why,
};

fn file(path: &str) -> UnsavedFile {
    UnsavedFile {
        path: path.into(),
        state: FileState::Untracked,
    }
}

fn commit(subject: &str) -> LossCommit {
    LossCommit {
        short_hash: "abc1234".into(),
        subject: subject.into(),
    }
}

#[test]
fn lists_are_cut_and_the_counts_are_not() {
    let work = RepositoryUnsaved::bounded(
        "api",
        (0..73).map(|n| file(&format!("f{n}"))).collect(),
        (0..61).map(|n| commit(&format!("c{n}"))).collect(),
        900,
        (0..21).map(|n| format!("s{n}")).collect(),
    );
    assert_eq!((work.files.len(), work.files_total), (50, 73));
    assert_eq!((work.commits.len(), work.commits_total), (50, 900));
    assert_eq!((work.stashes.len(), work.stashes_total), (20, 21));
    assert_eq!(work.files[0].path, "f0");
}

#[test]
fn text_of_a_repository_is_bounded_and_cannot_fake_a_line() {
    let long = "x".repeat(500);
    let work = RepositoryUnsaved::bounded(
        "api",
        vec![file("a\nb\u{202e}c\u{1b}[31m"), file(&long)],
        vec![commit("one\rtwo")],
        1,
        vec![format!("WIP\0{long}")],
    );
    assert_eq!(work.files[0].path, "a?b?c?[31m");
    // 200 characters and the mark of the cut.
    assert_eq!(work.files[1].path.chars().count(), 201);
    assert_eq!(work.commits[0].subject, "one?two");
    assert!(work.stashes[0].starts_with("WIP?x"));
    assert_eq!(work.stashes[0].chars().count(), 201);
}

#[test]
fn only_work_that_was_read_can_be_empty() {
    let clean = RepositoryUnsaved::bounded("api", vec![], vec![], 0, vec![]);
    let all = UnsavedWork::read(vec![clean.clone()]);
    assert!(all.is_empty());
    assert!(all.repositories.is_empty(), "a clean repository is no news");
    for why in [
        Why::Offline,
        Why::NotSupported,
        Why::TimedOut,
        Why::GitFailed,
    ] {
        let unknown = UnsavedWork::unknown(why);
        assert!(!unknown.is_empty(), "{why:?}");
        assert_eq!(unknown.read, ReadState::Unknown);
    }
    // Each kind counts alone, a commit also when only its number is known.
    for left in [
        RepositoryUnsaved::bounded("api", vec![file("f")], vec![], 0, vec![]),
        RepositoryUnsaved::bounded("api", vec![], vec![], 1, vec![]),
        RepositoryUnsaved::bounded("api", vec![], vec![], 0, vec!["s".into()]),
    ] {
        let work = UnsavedWork::read(vec![clean.clone(), left]);
        assert!(!work.is_empty());
        assert_eq!(work.repositories.len(), 1);
    }
}

#[test]
fn a_digest_names_what_was_shown() {
    let of = |n: usize| {
        let files = (0..n).map(|n| file(&format!("f{n}"))).collect();
        UnsavedWork::read(vec![RepositoryUnsaved::bounded(
            "api",
            files,
            vec![],
            0,
            vec![],
        )])
    };
    assert_eq!(of(3).digest(), of(3).digest());
    assert_ne!(of(3).digest(), of(4).digest());
    // One more than is listed still counts.
    assert_ne!(of(50).digest(), of(51).digest());
    let unknown = UnsavedWork::unknown(Why::Offline).digest();
    assert_eq!(unknown, UnsavedWork::unknown(Why::TimedOut).digest());
    assert_ne!(unknown, UnsavedWork::read(vec![]).digest());
}

#[test]
fn its_json_is_what_the_row_and_the_clients_read() {
    let work = UnsavedWork::read(vec![RepositoryUnsaved::bounded(
        "api",
        vec![file("new.txt")],
        vec![commit("fix")],
        1,
        vec![],
    )]);
    let json = serde_json::to_value(&work).unwrap();
    assert_eq!(json["read"], "read");
    assert_eq!(json["repositories"][0]["files"][0]["state"], "untracked");
    assert_eq!(json["repositories"][0]["commits"][0]["subject"], "fix");
    let unknown = serde_json::to_value(UnsavedWork::unknown(Why::GitFailed)).unwrap();
    assert_eq!(unknown["read"], "unknown");
    assert_eq!(unknown["why"], "git_failed");
}
