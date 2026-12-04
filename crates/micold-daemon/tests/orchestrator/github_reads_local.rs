//! #2126 T017 (US6, Constitution IV): characterization, green before and after M2. In local mode
//! (a client on the daemon itself, no orchestrator) the daemon still reads GitHub through
//! `github_reads.rs` with its own `gh` (a scripted source here), never over HTTP.
// unix-only: the fixture runs `git` on a temporary repository.
#![cfg(unix)]

use std::collections::BTreeMap;
use std::sync::Arc;

use micold_core::github::{FakeIssueSource, IssuePage};
use micold_core::protocol::messages::OperationResult;
use micold_core::pull_request::FakePullRequestSource;
use micold_daemon::github_reads::{self, GithubSource};
use micold_daemon::state::DaemonState;

use crate::history::catalog;
use crate::mcp::{git, init_repo};
use crate::ws_github::Scripted;

#[tokio::test(flavor = "multi_thread")]
async fn local_mode_reads_issues_through_the_daemons_own_gh() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path());
    git(
        dir.path(),
        &[
            "remote",
            "add",
            "origin",
            "https://github.com/octo/repo.git",
        ],
    );
    let issues = FakeIssueSource::new().with_page(IssuePage {
        issues: vec![micold_core::github::Issue::new(
            12,
            "Login fails".into(),
            vec![],
            "2026-12-01T10:00:00Z".into(),
        )],
        total_open: 1,
        next_cursor: None,
    });
    let source: Arc<dyn GithubSource> = Arc::new(Scripted {
        issues,
        prs: FakePullRequestSource::new().with_answer(BTreeMap::new()),
    });
    let state = Arc::new(DaemonState::new(catalog(dir.path(), vec![])));
    state.set_github_source(move |_| Some(Arc::clone(&source)));

    let answer = github_reads::issue_list(&state, dir.path().to_path_buf(), None)
        .await
        .expect("read with the daemon's source");
    let OperationResult::Issues {
        issues, total_open, ..
    } = answer
    else {
        panic!("not an issue list: {answer:?}");
    };
    assert_eq!((issues.len(), total_open), (1, 1));
    assert_eq!(issues[0].number, 12);

    // No source (no `gh` on this machine): refused as before, not read over HTTP.
    state.set_github_source(|_| None);
    let refusal = github_reads::issue_list(&state, dir.path().to_path_buf(), None)
        .await
        .unwrap_err();
    assert_eq!(refusal.code, "gh_missing");
}
