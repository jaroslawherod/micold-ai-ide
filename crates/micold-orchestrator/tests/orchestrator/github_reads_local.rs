//! #2126 T017 (US6, Constitution IV): characterization, green before and after M2. In local mode
//! (a client on the daemon itself, no orchestrator) the daemon still reads GitHub through
//! `github_reads.rs` with its own `gh` (a scripted source here), never over HTTP.
// unix-only: the fixture runs `git` on a temporary repository.
#![cfg(unix)]

use std::collections::BTreeMap;
use std::sync::Arc;

use micold_core::platform::protocol::messages::OperationResult;
use micold_core::review::pull_request::FakePullRequestSource;
use micold_core::trackers::github::{FakeIssueSource, IssuePage};
use micold_daemon::platform::state::DaemonState;
use micold_daemon::trackers::github_reads::{self, GithubSource};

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
        issues: vec![micold_core::trackers::github::Issue::new(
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

/// #2198: the list query leaves bodies out, so the listing must run the description pass: an issue
/// the daemon lists carries its body (what `{issue_body}` renders from), and a failed pass still
/// answers the list.
#[tokio::test(flavor = "multi_thread")]
async fn listed_issues_carry_their_bodies_from_the_description_pass() {
    use micold_core::trackers::github::{DescriptionPage, IssueLoadError};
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
    let listed = |descriptions: Result<DescriptionPage, IssueLoadError>| {
        let issues = FakeIssueSource::new()
            .with_page(IssuePage {
                issues: vec![micold_core::trackers::github::Issue::new(
                    12,
                    "Login fails".into(),
                    vec![],
                    "2026-12-01T10:00:00Z".into(),
                )],
                total_open: 1,
                next_cursor: None,
            })
            .with_descriptions(descriptions);
        let source: Arc<dyn GithubSource> = Arc::new(Scripted {
            issues,
            prs: FakePullRequestSource::new().with_answer(BTreeMap::new()),
        });
        let state = Arc::new(DaemonState::new(catalog(dir.path(), vec![])));
        state.set_github_source(move |_| Some(Arc::clone(&source)));
        (state, dir.path().to_path_buf())
    };
    let body_of = |answer: OperationResult| match answer {
        OperationResult::Issues { issues, .. } => issues[0].body.clone(),
        other => panic!("not an issue list: {other:?}"),
    };

    let (state, path) = listed(Ok(DescriptionPage {
        descriptions: vec![(12, "Login".into())],
        bodies: vec![(12, "Login fails on retry.\nSteps below.".into())],
        next_cursor: None,
    }));
    let answer = github_reads::issue_list(&state, path, None).await.unwrap();
    assert_eq!(body_of(answer), "Login fails on retry.\nSteps below.");

    let (state, path) = listed(Err(IssueLoadError::Other("offline".into())));
    let answer = github_reads::issue_list(&state, path, None).await.unwrap();
    assert_eq!(
        body_of(answer),
        "",
        "a failed pass leaves the list answered"
    );
}
