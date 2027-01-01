//! ci-reads: no test files
//!
//! #2126 T022 (FR-020): every executable the daemon and core start by a literal name is listed in
//! `scripts/checks/image-binaries.list`, so `scripts/checks/image-smoke.sh` checks it in the daemon image. A new
//! `Command::new("tool")` without a line there fails here, naming the tool and the file.
// unix-only: the sources are read by their repository paths.
#![cfg(unix)]

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

/// The literal binary names of `Command::new("...")` calls in `source`.
fn literals(source: &str) -> Vec<String> {
    const CALL: &str = "Command::new(";
    source
        .match_indices(CALL)
        .filter_map(|(at, _)| {
            let rest = source[at + CALL.len()..].trim_start().strip_prefix('"')?;
            rest.find('"').map(|end| rest[..end].to_owned())
        })
        .collect()
}

/// The binaries a list names: the first word of each line that is not blank or a comment.
fn listed(list: &str) -> BTreeSet<String> {
    list.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(|l| l.split_whitespace().next())
        .map(str::to_owned)
        .collect()
}

/// The literals of `sources` the `list` does not name, each with the file it appears in.
fn unlisted(sources: &[(PathBuf, String)], list: &str) -> Vec<(String, PathBuf)> {
    let known = listed(list);
    let mut missing = BTreeSet::new();
    for (path, text) in sources {
        for name in literals(text) {
            if !known.contains(&name) {
                missing.insert((name, path.clone()));
            }
        }
    }
    missing.into_iter().collect()
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).expect("a readable source directory") {
        let path = entry.expect("a directory entry").path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

#[test]
fn a_literal_binary_absent_from_the_list_is_reported_with_its_file() {
    let sources = vec![(
        PathBuf::from("src/x.rs"),
        r#"let a = Command::new("git"); let b = std::process::Command::new("rg");"#.to_owned(),
    )];
    let missing = unlisted(&sources, "# c\ngit daemon\n");
    assert_eq!(missing, vec![("rg".to_owned(), PathBuf::from("src/x.rs"))]);
}

#[test]
fn a_comment_or_a_blank_line_names_no_binary() {
    assert_eq!(
        listed("# gh daemon\n\n  \ngh daemon\nssh host # why\n"),
        ["gh", "ssh"].map(str::to_owned).into()
    );
}

/// #2247: a row may carry a third field `session`; only the first field names the binary, and blank
/// and comment-only rows (a commented-out `session` row too) still name nothing.
#[test]
fn a_three_field_row_names_its_first_field_only() {
    assert_eq!(
        listed("# c\n\njq daemon session\ncargo host session # through mise\n  # mise daemon session\ngit daemon\n"),
        ["cargo", "git", "jq"].map(str::to_owned).into()
    );
}

#[test]
fn every_literal_command_in_the_daemon_and_core_sources_is_in_the_image_list() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let list = fs::read_to_string(root.join("scripts/checks/image-binaries.list"))
        .expect("scripts/checks/image-binaries.list");
    let mut files = Vec::new();
    // Whole paths, so that the CI build plan sees what is read (scripts/ci/ci-plan.sh).
    for src in [
        "crates/micold-daemon/src",
        "crates/micold-orchestrator/src",
        "crates/micold-core/src",
    ] {
        rust_files(&root.join(src), &mut files);
    }
    let sources: Vec<(PathBuf, String)> = files
        .into_iter()
        .map(|p| {
            let text = fs::read_to_string(&p).expect("a readable source file");
            (p, text)
        })
        .collect();
    assert!(!sources.is_empty());
    let missing = unlisted(&sources, &list);
    assert!(
        missing.is_empty(),
        "executables started by name but absent from scripts/checks/image-binaries.list (add a line `<binary> daemon`, or `<binary> host # why`): {missing:?}"
    );
    assert!(
        listed(&list).contains("gh"),
        "gh is listed explicitly: it is started from a variable"
    );
}
