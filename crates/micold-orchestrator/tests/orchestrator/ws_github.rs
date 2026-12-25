//! #2061 T074, T075 (FR-021, contracts/projects-ws.md *GitHub*): over `/api/ws` a signed-in client
//! lists and searches a project's open GitHub issues and reads each worktree's pull request, check
//! and issue status, all through the daemon's own `gh` (decision D7; a scripted source here), and
//! each way it cannot is refused with a reason the client translates.
// unix-only: the fixtures run `git` on temporary repositories.
#![cfg(unix)]

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Instant;

use micold_core::review::browse::FileReadFailure;
use micold_core::review::pull_request::{
    BranchPullRequest, CheckStatus, DiffReadFailure, FakePullRequestSource, PrState,
    PullRequestSource, PullRequestStatus, ReadingFailure, ReviewState, StatusReading, TreeListing,
};
use micold_core::review::RelPath;
use micold_core::trackers::github::{
    DescriptionPage, FakeIssueSource, GithubRepo, Issue, IssueLoadError, IssueLookup,
    IssueLookupError, IssuePage, IssueSnapshot, IssueSource,
};
use micold_core::trackers::issue_details::{IssueDetails, IssueDetailsSource};
use micold_daemon::platform::state::DaemonState;
use micold_daemon::trackers::github_reads::GithubSource;
use serde_json::{json, Value};

use crate::history::catalog;
use crate::mcp::{git, init_repo};
use crate::ws_session_control::project_and_root;
use crate::ws_support::{Api, Ws};

/// A scripted `gh`: issues from one fake, pull requests from the other.
pub(crate) struct Scripted {
    pub(crate) issues: FakeIssueSource,
    pub(crate) prs: FakePullRequestSource,
}

impl IssueDetailsSource for Scripted {
    fn read_details(
        &self,
        repo: &GithubRepo,
        number: u32,
        deadline: Instant,
    ) -> Result<IssueDetails, IssueLoadError> {
        self.issues.read_details(repo, number, deadline)
    }
}

impl IssueLookup for Scripted {
    fn read_issue(
        &self,
        repo: &GithubRepo,
        number: u32,
    ) -> Result<IssueSnapshot, IssueLookupError> {
        self.issues.read_issue(repo, number)
    }
}

impl IssueSource for Scripted {
    fn list_open(
        &self,
        repo: &GithubRepo,
        cursor: Option<&str>,
    ) -> Result<IssuePage, IssueLoadError> {
        self.issues.list_open(repo, cursor)
    }

    fn search_open(&self, repo: &GithubRepo, text: &str) -> Result<Vec<Issue>, IssueLoadError> {
        self.issues.search_open(repo, text)
    }

    fn describe_open(
        &self,
        repo: &GithubRepo,
        cursor: Option<&str>,
    ) -> Result<DescriptionPage, IssueLoadError> {
        self.issues.describe_open(repo, cursor)
    }
}

impl PullRequestSource for Scripted {
    fn read(
        &self,
        repo: &GithubRepo,
        branches: &[String],
        now: u64,
    ) -> Result<StatusReading, ReadingFailure> {
        self.prs.read(repo, branches, now)
    }

    fn list_branches(
        &self,
        repo: &GithubRepo,
        branches: &[String],
        now: u64,
    ) -> Result<Vec<BranchPullRequest>, ReadingFailure> {
        self.prs.list_branches(repo, branches, now)
    }

    fn diff(&self, repo: &GithubRepo, number: u64, now: u64) -> Result<String, DiffReadFailure> {
        self.prs.diff(repo, number, now)
    }

    fn file_at(
        &self,
        repo: &GithubRepo,
        commit: &str,
        path: &RelPath,
        now: u64,
    ) -> Result<Vec<u8>, FileReadFailure> {
        self.prs.file_at(repo, commit, path, now)
    }

    fn tree_at(
        &self,
        repo: &GithubRepo,
        commit: &str,
        now: u64,
    ) -> Result<TreeListing, FileReadFailure> {
        self.prs.tree_at(repo, commit, now)
    }
}

fn issue(number: u64, title: &str) -> Issue {
    Issue::new(
        number,
        title.into(),
        vec!["bug".into()],
        "2026-12-01T10:00:00Z".into(),
    )
    .reported_by("octo")
}

/// A repository with a GitHub `origin`, linked as daemon `d1` with `source` as its `gh` and pull
/// request status on.
async fn linked(
    dir: &std::path::Path,
    source: Option<Scripted>,
) -> (Api, crate::linked_daemon::Daemon) {
    linked_with(dir, source, true).await
}

/// [`linked`], with pull request status `prs_on`.
pub(crate) async fn linked_with(
    dir: &std::path::Path,
    source: Option<Scripted>,
    prs_on: bool,
) -> (Api, crate::linked_daemon::Daemon) {
    init_repo(dir);
    git(
        dir,
        &[
            "remote",
            "add",
            "origin",
            "https://github.com/octo/repo.git",
        ],
    );
    let api = Api::start().await;
    let source: Option<Arc<dyn GithubSource>> = source.map(|s| Arc::new(s) as _);
    let daemon = api
        .daemon_with("d1", catalog(dir, vec![]), move |state: &DaemonState| {
            state.set_pr_status_enabled(prs_on).unwrap();
            state.set_github_source(move |_| source.clone());
        })
        .await;
    (api, daemon)
}

pub(crate) async fn ask(ws: &mut Ws, id: u64, kind: &str, project: &str, extra: Value) -> Value {
    let mut request = json!({"id":id,"type":kind,"daemon":"d1","project":project});
    if let (Some(request), Some(extra)) = (request.as_object_mut(), extra.as_object()) {
        request.extend(extra.clone());
    }
    ws.ask(request).await
}

#[tokio::test(flavor = "multi_thread")]
async fn issues_are_listed_and_searched_and_worktrees_show_their_pull_request_and_issue() {
    let dir = tempfile::tempdir().unwrap();
    let status = PullRequestStatus {
        number: 30,
        title: "Fix login".into(),
        url: "https://github.com/octo/repo/pull/30".into(),
        state: PrState::Draft {
            checks: CheckStatus::Failing,
        },
        review: ReviewState::ReviewRequired,
        head: "abc".into(),
        conflict: false,
    };
    let source = Scripted {
        issues: FakeIssueSource::new()
            .with_page(IssuePage {
                issues: vec![issue(12, "Login fails"), issue(7, "Slow start")],
                total_open: 2,
                next_cursor: None,
            })
            // The list query carries no bodies: they come from the description pass (#2198).
            .with_descriptions(Ok(micold_core::trackers::github::DescriptionPage {
                descriptions: vec![(12, "Login".into())],
                bodies: vec![(12, "Login fails on retry.".into())],
                next_cursor: None,
            }))
            .with_search(Ok(vec![issue(12, "Login fails")]))
            .with_lookup(Err(IssueLookupError::NotOpenIssue { closed: true })),
        prs: FakePullRequestSource::new()
            .with_answer(BTreeMap::from([("fix/12_login".to_owned(), status)])),
    };
    let (api, _daemon) = linked(dir.path(), Some(source)).await;
    let mut ws = api.client().await;
    let (project, _root) = project_and_root(&mut ws).await;

    let listed = ask(&mut ws, 1, "list_issues", &project, json!({})).await;
    assert_eq!(listed["type"], "issues", "{listed}");
    assert_eq!(listed["total_open"], 2, "{listed}");
    assert_eq!(listed["complete"], true, "{listed}");
    assert_eq!(
        listed["issues"][0],
        json!({"number":12,"title":"Login fails","labels":["bug"],
               "updated_at":"2026-12-01T10:00:00Z","author":"octo",
               "body":"Login fails on retry."}),
        "{listed}"
    );

    let searched = ask(
        &mut ws,
        2,
        "list_issues",
        &project,
        json!({"search":"login"}),
    )
    .await;
    assert_eq!(searched["type"], "issues", "{searched}");
    assert_eq!(
        searched["issues"].as_array().map(Vec::len),
        Some(1),
        "{searched}"
    );
    assert_eq!(
        searched["complete"], false,
        "a search is never the whole set: {searched}"
    );

    let created = ask(
        &mut ws,
        3,
        "create_worktree",
        &project,
        json!({"branch":"fix/12_login","from":"new"}),
    )
    .await;
    let location = created["location"].as_str().expect("a location").to_owned();

    let reviewed = ask(&mut ws, 4, "review_status", &project, json!({})).await;
    assert_eq!(reviewed["type"], "review_status", "{reviewed}");
    assert_eq!(
        reviewed["rows"],
        json!([{
            "location": location,
            "branch": "fix/12_login",
            "pull_request": {"number":30,"title":"Fix login",
                "url":"https://github.com/octo/repo/pull/30","state":"draft",
                "checks":"failing","review":"review_required","conflict":false},
            "issue": {"number":12,"open":false}
        }]),
        "{reviewed}"
    );
    assert_eq!(reviewed["pull_requests"], true, "{reviewed}");
}

#[tokio::test(flavor = "multi_thread")]
async fn each_way_github_cannot_be_read_is_refused_with_its_reason() {
    let failing = Scripted {
        issues: FakeIssueSource::new().with_error(IssueLoadError::NotSignedIn),
        prs: FakePullRequestSource::new().with_failure(ReadingFailure::Unavailable),
    };
    let dir = tempfile::tempdir().unwrap();
    let (api, _daemon) = linked(dir.path(), Some(failing)).await;
    let mut ws = api.client().await;
    let (project, _root) = project_and_root(&mut ws).await;
    let refused = ask(&mut ws, 1, "list_issues", &project, json!({})).await;
    assert_eq!(refused["reason"], "not_signed_in", "{refused}");
    ask(
        &mut ws,
        2,
        "create_worktree",
        &project,
        json!({"branch":"spike","from":"new"}),
    )
    .await;
    let refused = ask(&mut ws, 3, "review_status", &project, json!({})).await;
    assert_eq!(refused["reason"], "github_unavailable", "{refused}");
    let nowhere = ask(&mut ws, 4, "list_issues", "elsewhere", json!({})).await;
    assert_eq!(nowhere["code"], "not_found", "{nowhere}");

    let dir = tempfile::tempdir().unwrap();
    let (api, _daemon) = linked(dir.path(), None).await;
    let mut ws = api.client().await;
    let (project, _root) = project_and_root(&mut ws).await;
    let refused = ask(&mut ws, 1, "list_issues", &project, json!({})).await;
    assert_eq!(refused["reason"], "gh_missing", "{refused}");

    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path());
    let api = Api::start().await;
    let _daemon = api.daemon("d1", catalog(dir.path(), vec![])).await;
    let mut ws = api.client().await;
    let (project, _root) = project_and_root(&mut ws).await;
    let refused = ask(&mut ws, 1, "list_issues", &project, json!({})).await;
    assert_eq!(refused["reason"], "no_github_remote", "{refused}");
    ask(
        &mut ws,
        2,
        "create_worktree",
        &project,
        json!({"branch":"spike","from":"new"}),
    )
    .await;
    let refused = ask(&mut ws, 3, "review_status", &project, json!({})).await;
    assert_eq!(refused["reason"], "no_github_remote", "{refused}");

    // Pull request status off (the default, 040 FR-030): no pull request is read, so a source
    // that cannot read them is never asked.
    let dir = tempfile::tempdir().unwrap();
    let unread = Scripted {
        issues: FakeIssueSource::new()
            .with_lookup(Err(IssueLookupError::NotOpenIssue { closed: true })),
        prs: FakePullRequestSource::new().with_failure(ReadingFailure::Unavailable),
    };
    let (api, _daemon) = linked_with(dir.path(), Some(unread), false).await;
    let mut ws = api.client().await;
    let (project, _root) = project_and_root(&mut ws).await;
    ask(
        &mut ws,
        1,
        "create_worktree",
        &project,
        json!({"branch":"fix/12_login","from":"new"}),
    )
    .await;
    let off = ask(&mut ws, 2, "review_status", &project, json!({})).await;
    assert_eq!(off["pull_requests"], false, "{off}");
    assert_eq!(off["rows"][0]["pull_request"], Value::Null, "{off}");
    assert_eq!(
        off["rows"][0]["issue"],
        json!({"number":12,"open":false}),
        "issues are still read: {off}"
    );
}
