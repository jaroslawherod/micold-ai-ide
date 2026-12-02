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
    /// `github_disabled`, `no_github_remote`, `gh_missing`, `not_signed_in`, `no_access`,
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

/// How many issue reads (`gh` runs) one review status runs at a time.
const ISSUE_READS_AT_ONCE: usize = 6;

/// How long the issue reads of one review status may take, all chunks together: below the
/// orchestrator's 30 s deadline with a pull request read (one 10 s `gh` run per chunk) before them.
const ISSUE_READS_BUDGET: std::time::Duration = std::time::Duration::from_secs(12);

/// The open state of each distinct issue `dir_names` name, read [`ISSUE_READS_AT_ONCE`] at a time
/// and no new chunk after [`ISSUE_READS_BUDGET`]; an unreadable one is left out. When none could be
/// read and a read failed, that failure (not signed in, offline, ...) is the answer.
fn issue_states(
    source: &dyn GithubSource,
    repo: &GithubRepo,
    dir_names: &[&str],
) -> Result<std::collections::BTreeMap<u32, bool>, GithubRefusal> {
    let mut numbers: Vec<u32> = dir_names
        .iter()
        .filter_map(|d| micold_core::naming::ticket(d)?.parse().ok())
        .collect();
    numbers.sort_unstable();
    numbers.dedup();
    let began = std::time::Instant::now();
    let mut states = std::collections::BTreeMap::new();
    let mut failure: Option<IssueLoadError> = None;
    for chunk in numbers.chunks(ISSUE_READS_AT_ONCE) {
        if began.elapsed() >= ISSUE_READS_BUDGET {
            tracing::warn!(left = chunk.len(), "issue state reads cut at their budget");
            break;
        }
        std::thread::scope(|scope| {
            let reads: Vec<_> = chunk
                .iter()
                .map(|&n| (n, scope.spawn(move || source.read_issue(repo, n))))
                .collect();
            for (number, read) in reads {
                match read.join() {
                    Ok(Ok(_)) => {
                        states.insert(number, true);
                    }
                    Ok(Err(IssueLookupError::NotOpenIssue { closed: true })) => {
                        states.insert(number, false);
                    }
                    // Not an issue (a pull request's number, or none): nothing to show.
                    Ok(Err(IssueLookupError::NotOpenIssue { closed: false })) => {}
                    Ok(Err(IssueLookupError::Load(error))) => {
                        failure.get_or_insert(error);
                    }
                    Err(_) => tracing::warn!(number, "an issue state read panicked"),
                }
            }
        });
    }
    match failure {
        Some(error) if states.is_empty() => Err(issue_refusal(&error)),
        _ => Ok(states),
    }
}

/// The answer to `ReviewStatus`: each worktree with a branch, its pull request and its issue.
/// While pull request status is off (the default, feature 040 FR-030) no pull request is read and
/// `pull_requests` is `false`; while GitHub issues are off no issue is and `issues` is `false`.
/// With both off GitHub is not asked.
pub async fn review_status(
    state: &Arc<DaemonState>,
    project: PathBuf,
) -> Result<OperationResult, GithubRefusal> {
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
    let (prs_on, issues_on) = (state.pr_status_enabled(), state.github_issues_enabled());
    let bare = |worktrees: Vec<(String, String)>| -> Vec<WorktreeReview> {
        worktrees
            .into_iter()
            .map(|(dir_name, branch)| WorktreeReview {
                dir_name,
                branch,
                pull_request: None,
                issue: None,
            })
            .collect()
    };
    if worktrees.is_empty() || !(prs_on || issues_on) {
        return Ok(OperationResult::ReviewStatus {
            rows: bare(worktrees),
            pull_requests: prs_on,
            issues: issues_on,
        });
    }
    let state = Arc::clone(state);
    blocking(move || {
        let (repo, source) = connect(&state, &project)?;
        let mut rows = bare(worktrees);
        if prs_on {
            let branches: Vec<String> = rows.iter().map(|r| r.branch.clone()).collect();
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_secs());
            let reading = source
                .read(&repo, &branches, now)
                .map_err(reading_refusal)?;
            for row in &mut rows {
                row.pull_request = reading.statuses.get(&row.branch).map(pull_request_row);
            }
        }
        if issues_on {
            let dir_names: Vec<&str> = rows.iter().map(|r| r.dir_name.as_str()).collect();
            let states = issue_states(source.as_ref(), &repo, &dir_names)?;
            for row in &mut rows {
                let number =
                    micold_core::naming::ticket(&row.dir_name).and_then(|t| t.parse::<u32>().ok());
                row.issue = number.and_then(|n| {
                    states.get(&n).map(|&open| IssueState {
                        number: u64::from(n),
                        open,
                    })
                });
            }
        }
        Ok(OperationResult::ReviewStatus {
            rows,
            pull_requests: prs_on,
            issues: issues_on,
        })
    })
    .await
}
