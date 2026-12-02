//! The web client's GitHub reads (#2061 M4c1, plan.md *M4c design*): a project's open issues and
//! each worktree's pull request, check and issue status, read with this machine's own `gh` login
//! (decision D7). The web never sends or sees a token.
//!
//! A failure is a [`GithubRefusal`]: a stable code the client translates, and a message for logs.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use micold_core::git::{parse_remote_list, Git, GitCli};
use micold_core::github::{
    choose_remote, load_listing, GithubRepo, Issue, IssueLoadError, IssueLookupError, IssueSource,
    RemoteChoice,
};
use micold_core::protocol::messages::{
    ChecksState, IssueRow, IssueState, OperationResult, PullRequestRow, PullRequestState,
    ReviewDecision, WorktreeReview,
};
use micold_core::pull_request::{
    CheckStatus, PrState, PullRequestSource, PullRequestStatus, ReadingFailure, ReviewState,
};

use crate::state::DaemonState;

/// What the web's GitHub reads go through: issues and pull requests, from one `gh`.
pub trait GithubSource: IssueSource + PullRequestSource + Send + Sync {}

impl<T: IssueSource + PullRequestSource + Send + Sync> GithubSource for T {}

/// Why a GitHub read was refused: a code the client translates and a message for logs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GithubRefusal {
    /// `github_disabled`, `pr_status_disabled`, `no_github_remote`, `gh_missing`, `not_signed_in`, `no_access`,
    /// `offline`, `rate_limited`, `timed_out`, `github_unavailable` or `github_failed`.
    pub code: &'static str,
    /// What happened, for logs.
    pub message: String,
}

impl GithubRefusal {
    fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

/// The code of an issue read's failure.
fn issue_refusal(error: &IssueLoadError) -> GithubRefusal {
    let code = match error {
        IssueLoadError::ToolMissing => "gh_missing",
        IssueLoadError::NotSignedIn | IssueLoadError::CredentialsRefused => "not_signed_in",
        IssueLoadError::NoAccess => "no_access",
        IssueLoadError::Offline | IssueLoadError::Unreachable(_) => "offline",
        IssueLoadError::RateLimited => "rate_limited",
        IssueLoadError::TimedOut => "timed_out",
        IssueLoadError::NotJiraCloud | IssueLoadError::Other(_) => "github_failed",
    };
    GithubRefusal::new(code, format!("could not read GitHub issues: {error:?}"))
}

/// The code of a pull request reading's failure.
fn reading_refusal(failure: ReadingFailure) -> GithubRefusal {
    let code = match failure {
        ReadingFailure::Unavailable => "github_unavailable",
        ReadingFailure::Passing => "github_failed",
        ReadingFailure::RateLimited { .. } => "rate_limited",
    };
    GithubRefusal::new(code, format!("could not read pull requests: {failure:?}"))
}

/// The project's GitHub repository and the source to read it with. **Blocking.**
fn connect(
    state: &DaemonState,
    project: &Path,
) -> Result<(GithubRepo, Arc<dyn GithubSource>), GithubRefusal> {
    let (repo_path, _) = state
        .project_repo(project)
        .ok_or_else(|| GithubRefusal::new("github_failed", "not a known project"))?;
    let raw = GitCli::new()
        .remote_list(&repo_path)
        .map_err(|e| GithubRefusal::new("github_failed", format!("git remote failed: {e}")))?;
    let repo = match choose_remote(&state.resolve_ssh_aliases(parse_remote_list(&raw))) {
        RemoteChoice::Github { repo, .. } => repo,
        RemoteChoice::NoGithubRemote => {
            return Err(GithubRefusal::new(
                "no_github_remote",
                "this repository has no GitHub remote",
            ))
        }
    };
    let source = state
        .github_source(project)
        .ok_or_else(|| GithubRefusal::new("gh_missing", "gh was not found on this machine"))?;
    Ok((repo, source))
}

/// Run `read` on the blocking pool.
async fn blocking<T: Send + 'static>(
    read: impl FnOnce() -> Result<T, GithubRefusal> + Send + 'static,
) -> Result<T, GithubRefusal> {
    tokio::task::spawn_blocking(read)
        .await
        .unwrap_or_else(|e| Err(GithubRefusal::new("github_failed", e.to_string())))
}

fn issue_row(issue: &Issue) -> IssueRow {
    IssueRow {
        number: issue.number(),
        title: issue.title().to_owned(),
        labels: issue.labels().to_vec(),
        updated_at: issue.updated_at().to_owned(),
        author: issue.reporter().to_owned(),
    }
}

/// The answer to `IssueList`: the open issues, or GitHub's hits for `search`.
pub async fn issue_list(
    state: &Arc<DaemonState>,
    project: PathBuf,
    search: Option<String>,
) -> Result<OperationResult, GithubRefusal> {
    if !state.github_issues_enabled() {
        return Err(GithubRefusal::new(
            "github_disabled",
            "GitHub issues are turned off in Settings",
        ));
    }
    let state = Arc::clone(state);
    blocking(move || {
        let (repo, source) = connect(&state, &project)?;
        let search = search.as_deref().map(str::trim).filter(|s| !s.is_empty());
        let (issues, total_open, complete) = match search {
            // GitHub's first hits, in its order: never the whole set, so never `complete`.
            Some(text) => {
                let hits = source
                    .search_open(&repo, text)
                    .map_err(|e| issue_refusal(&e))?;
                let held = hits.len() as u64;
                (hits, held, false)
            }
            None => {
                let listing =
                    load_listing(source.as_ref(), &repo).map_err(|e| issue_refusal(&e))?;
                (listing.issues, listing.total_open, listing.complete)
            }
        };
        Ok(OperationResult::Issues {
            issues: issues.iter().map(issue_row).collect(),
            total_open,
            complete,
        })
    })
    .await
}

fn pull_request_row(status: &PullRequestStatus) -> PullRequestRow {
    let (state, checks) = match status.state {
        PrState::Open { checks } => (PullRequestState::Open, checks),
        PrState::Draft { checks } => (PullRequestState::Draft, checks),
        PrState::Merged => (PullRequestState::Merged, CheckStatus::None),
        PrState::Closed => (PullRequestState::Closed, CheckStatus::None),
    };
    PullRequestRow {
        number: status.number,
        title: status.title.clone(),
        url: status.url.clone(),
        state,
        checks: match checks {
            CheckStatus::None => ChecksState::None,
            CheckStatus::Pending => ChecksState::Pending,
            CheckStatus::Passing => ChecksState::Passing,
            CheckStatus::Failing => ChecksState::Failing,
        },
        review: match status.review {
            ReviewState::None => ReviewDecision::None,
            ReviewState::Approved => ReviewDecision::Approved,
            ReviewState::ChangesRequested => ReviewDecision::ChangesRequested,
            ReviewState::ReviewRequired => ReviewDecision::ReviewRequired,
        },
        conflict: status.conflict,
    }
}

/// The issue `dir_name` names, as far as it could be read: an unreadable one is left out.
fn issue_state(source: &dyn GithubSource, repo: &GithubRepo, dir_name: &str) -> Option<IssueState> {
    let number: u32 = micold_core::naming::ticket(dir_name)?.parse().ok()?;
    let open = match source.read_issue(repo, number) {
        Ok(_) => true,
        Err(IssueLookupError::NotOpenIssue { closed: true }) => false,
        Err(_) => return None,
    };
    Some(IssueState {
        number: u64::from(number),
        open,
    })
}

/// The answer to `ReviewStatus`: each worktree with a branch, its pull request and its issue.
/// Refused `pr_status_disabled` while pull request status is off (feature 040 FR-030: nothing is
/// sent to GitHub for it before the user turns it on).
pub async fn review_status(
    state: &Arc<DaemonState>,
    project: PathBuf,
) -> Result<OperationResult, GithubRefusal> {
    if !state.pr_status_enabled() {
        return Err(GithubRefusal::new(
            "pr_status_disabled",
            "pull request status is turned off in Settings",
        ));
    }
    let worktrees: Vec<(String, String)> = state
        .catalog_snapshot()
        .projects
        .into_iter()
        .find(|p| p.path == project)
        .map(|p| {
            p.worktrees
                .into_iter()
                .filter_map(|w| Some((w.dir_name, w.branch?)))
                .collect()
        })
        .unwrap_or_default();
    if worktrees.is_empty() {
        return Ok(OperationResult::ReviewStatus { rows: vec![] });
    }
    let issues_on = state.github_issues_enabled();
    let state = Arc::clone(state);
    blocking(move || {
        let (repo, source) = connect(&state, &project)?;
        let branches: Vec<String> = worktrees.iter().map(|(_, b)| b.clone()).collect();
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let reading = source
            .read(&repo, &branches, now)
            .map_err(reading_refusal)?;
        // One `gh` run per named issue: run side by side, so the reply waits for the slowest.
        let issues: Vec<Option<IssueState>> = std::thread::scope(|scope| {
            let reads: Vec<_> = worktrees
                .iter()
                .map(|(dir_name, _)| {
                    let (source, repo) = (source.as_ref(), &repo);
                    scope.spawn(move || {
                        issues_on
                            .then(|| issue_state(source, repo, dir_name))
                            .flatten()
                    })
                })
                .collect();
            reads
                .into_iter()
                .map(|read| read.join().ok().flatten())
                .collect()
        });
        let rows = worktrees
            .into_iter()
            .zip(issues)
            .map(|((dir_name, branch), issue)| WorktreeReview {
                pull_request: reading.statuses.get(&branch).map(pull_request_row),
                issue,
                dir_name,
                branch,
            })
            .collect();
        Ok(OperationResult::ReviewStatus { rows })
    })
    .await
}
