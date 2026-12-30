//! The web client's GitHub reads (#2061 M4c1, plan.md *M4c design*): a project's open issues and
//! each worktree's pull request, check and issue status, read with this machine's own `gh` login
//! (decision D7). The web never sends or sees a token.
//!
//! A failure is a [`GithubRefusal`]: a stable code the client translates, and a message for logs.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use micold_core::platform::protocol::messages::{
    CatalogSnapshot, ChangeFileDiff, ChecksState, ClientMsg, IssueRow, IssueState, OperationResult,
    PullRequestRow, PullRequestState, ReviewDecision, WorktreeReview,
};
use micold_core::review::pull_request::{
    CheckStatus, DiffReadFailure, PrState, PullRequestSource, PullRequestStatus, ReadingFailure,
    ReviewState,
};
use micold_core::trackers::github::{
    choose_remote, describe_listed, load_listing, next_description_cursor, GithubRepo, Issue,
    IssueLoadError, IssueLookupError, IssueSource, RemoteChoice,
};
use micold_core::workspaces::git::{parse_remote_list, Git, GitCli};

use crate::platform::state::DaemonState;

/// What the web's GitHub reads go through: issues and pull requests, from one `gh`.
pub trait GithubSource: IssueSource + PullRequestSource + Send + Sync {}

impl<T: IssueSource + PullRequestSource + Send + Sync> GithubSource for T {}

/// Why a GitHub read was refused: a code the client translates and a message for logs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GithubRefusal {
    /// `github_disabled`, `no_github_remote`, `gh_missing`, `not_signed_in`, `no_access`,
    /// `offline`, `rate_limited`, `timed_out`, `github_unavailable`, `pr_too_large`,
    /// `not_found`, `pr_not_found`, `not_in_pr`, `pr_moved`, `diff_too_large` or `github_failed`.
    pub code: &'static str,
    /// What happened, for logs.
    pub message: String,
}

impl GithubRefusal {
    /// Refusal `code` with `message`.
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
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

/// The open issues of `repo`, or GitHub's hits for `search`, how many are open and whether these
/// are all. The bodies of a list are left out. **Blocking.**
pub fn open_issues(
    source: &dyn IssueSource,
    repo: &GithubRepo,
    search: Option<&str>,
) -> Result<(Vec<Issue>, u64, bool), IssueLoadError> {
    match search.map(str::trim).filter(|s| !s.is_empty()) {
        // GitHub's first hits, in its order: never the whole set, so never `complete`.
        Some(text) => {
            let hits = source.search_open(repo, text)?;
            let held = hits.len() as u64;
            Ok((hits, held, false))
        }
        None => {
            let listing = load_listing(source, repo)?;
            Ok((listing.issues, listing.total_open, listing.complete))
        }
    }
}

/// The second pass of the listing (038 FR-024): the list query leaves the bodies out, so read them
/// page by page and put each on its issue, for the default prompt's `{issue_body}` (#2198). A
/// failed page ends the pass: the issues keep what they hold and the list is still answered.
fn describe_issues(source: &dyn IssueSource, repo: &GithubRepo, issues: &mut [Issue]) {
    let (mut cursor, mut pages_read) = (None::<String>, 0);
    loop {
        let Ok(page) = source.describe_open(repo, cursor.as_deref()) else {
            return;
        };
        pages_read += 1;
        describe_listed(issues, &page);
        match next_description_cursor(cursor.as_deref(), &page, pages_read) {
            Some(next) => cursor = Some(next),
            None => return,
        }
    }
}

fn issue_row(issue: &Issue) -> IssueRow {
    IssueRow {
        number: issue.number(),
        title: issue.title().to_owned(),
        labels: issue.labels().to_vec(),
        updated_at: issue.updated_at().to_owned(),
        author: issue.reporter().to_owned(),
        body: issue.body().to_owned(),
    }
}

/// How a project's repository and source are found: the daemon's own `git` remote and `gh`
/// ([`connect`]), or the orchestrator's project identity and token (#2126). **Blocking.**
pub type SourceOf<'a> =
    dyn Fn(&Path) -> Result<(GithubRepo, Arc<dyn GithubSource>), GithubRefusal> + 'a;

/// What the five reads need besides GitHub (#2126): the daemon's catalog, its two GitHub settings
/// and how a project is connected. The daemon fills it from its own state; the orchestrator from
/// the daemon's `Welcome` and its token store. Every read is **blocking**.
pub struct Reads<'a> {
    /// The daemon's projects and worktrees.
    pub catalog: &'a CatalogSnapshot,
    /// Pull request status on (feature 040 FR-030).
    pub pull_requests: bool,
    /// GitHub issues on.
    pub issues: bool,
    /// The repository and the source of a project.
    pub source_of: &'a SourceOf<'a>,
}

impl Reads<'_> {
    /// The answer to `ask` when it is one of the five reads, else `None`.
    pub fn answer(&self, ask: &ClientMsg) -> Option<Result<OperationResult, GithubRefusal>> {
        Some(match ask {
            ClientMsg::IssueList {
                project, search, ..
            } => self.issue_list(project, search.as_deref()),
            ClientMsg::ReviewStatus { project, .. } => self.review_status(project),
            ClientMsg::PrChanges {
                project, number, ..
            } => self.pr_changes(project, *number),
            ClientMsg::PrHead {
                project,
                worktree,
                number,
                ..
            } => self
                .pr_head(project, worktree, *number)
                .map(|pr| OperationResult::PrHead { pr }),
            ClientMsg::PrFileDiff {
                project,
                worktree,
                number,
                path,
                force_large,
                ..
            } => self.pr_file_diff(project, worktree, *number, path, *force_large),
            _ => return None,
        })
    }

    /// The answer to `IssueList`: the open issues, or GitHub's hits for `search`.
    pub fn issue_list(
        &self,
        project: &Path,
        search: Option<&str>,
    ) -> Result<OperationResult, GithubRefusal> {
        if !self.issues {
            return Err(GithubRefusal::new(
                "github_disabled",
                "GitHub issues are turned off in Settings",
            ));
        }
        let (repo, source) = (self.source_of)(project)?;
        let search = search.map(str::trim).filter(|s| !s.is_empty());
        let (mut issues, total_open, complete) =
            open_issues(source.as_ref(), &repo, search).map_err(|e| issue_refusal(&e))?;
        if search.is_none() {
            describe_issues(source.as_ref(), &repo, &mut issues);
        }
        Ok(OperationResult::Issues {
            issues: issues.iter().map(issue_row).collect(),
            total_open,
            complete,
        })
    }

    /// The answer to `ReviewStatus`: each worktree with a branch, its pull request and its
    /// issue. While pull request status is off (feature 040 FR-030) no pull request
    /// is read and `pull_requests` is `false`; while GitHub issues are off no issue is and
    /// `issues` is `false`. With both off GitHub is not asked.
    pub fn review_status(&self, project: &Path) -> Result<OperationResult, GithubRefusal> {
        let mut rows: Vec<WorktreeReview> = self
            .catalog
            .projects
            .iter()
            .find(|p| p.path == project)
            .map(|p| {
                p.worktrees
                    .iter()
                    .filter_map(|w| {
                        Some(WorktreeReview {
                            dir_name: w.dir_name.clone(),
                            branch: w.branch.clone()?,
                            pull_request: None,
                            issue: None,
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        let (prs_on, issues_on) = (self.pull_requests, self.issues);
        if !rows.is_empty() && (prs_on || issues_on) {
            let (repo, source) = (self.source_of)(project)?;
            if prs_on {
                let branches: Vec<String> = rows.iter().map(|r| r.branch.clone()).collect();
                let now = micold_core::platform::unix_time::unix_secs();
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
                    let number = micold_core::workspaces::naming::ticket(&row.dir_name)
                        .and_then(|t| t.parse::<u32>().ok());
                    row.issue = number.and_then(|n| {
                        states.get(&n).map(|&open| IssueState {
                            number: u64::from(n),
                            open,
                        })
                    });
                }
            }
        }
        Ok(OperationResult::ReviewStatus {
            rows,
            pull_requests: prs_on,
            issues: issues_on,
        })
    }

    /// The answer to `PrChanges` (#2061 M5e4): pull request `number`'s files and their change
    /// ids. Refused `github_disabled` while pull request status is off.
    pub fn pr_changes(
        &self,
        project: &Path,
        number: u64,
    ) -> Result<OperationResult, GithubRefusal> {
        self.require_pr_status()?;
        let (repo, source) = (self.source_of)(project)?;
        pr_changes_from(source.as_ref(), &repo, number)
    }

    /// The answer to `PrHead` (#2061 M5e6a): pull request `number` of the worktree's branch.
    pub fn pr_head(
        &self,
        project: &Path,
        worktree: &str,
        number: u64,
    ) -> Result<micold_core::platform::protocol::messages::PrSend, GithubRefusal> {
        self.require_pr_status()?;
        let branch = self.worktree_branch(project, worktree)?;
        let (repo, source) = (self.source_of)(project)?;
        pr_head_from(source.as_ref(), &repo, &branch, number)
    }

    /// The answer to `PrFileDiff` (#2061 M5e6a): one file's diff of pull request `number` of
    /// the worktree's branch, with the head read just before it.
    pub fn pr_file_diff(
        &self,
        project: &Path,
        worktree: &str,
        number: u64,
        path: &str,
        force_large: bool,
    ) -> Result<OperationResult, GithubRefusal> {
        self.require_pr_status()?;
        let branch = self.worktree_branch(project, worktree)?;
        let (repo, source) = (self.source_of)(project)?;
        pr_file_diff_from(source.as_ref(), &repo, &branch, number, path, force_large)
    }

    /// Refused `github_disabled` while pull request status is off (feature 040 FR-030).
    fn require_pr_status(&self) -> Result<(), GithubRefusal> {
        if self.pull_requests {
            Ok(())
        } else {
            Err(GithubRefusal::new(
                "github_disabled",
                "pull request status is turned off in Settings",
            ))
        }
    }

    /// The branch worktree `worktree` of `project` has checked out, from the catalog.
    fn worktree_branch(&self, project: &Path, worktree: &str) -> Result<String, GithubRefusal> {
        self.catalog
            .projects
            .iter()
            .find(|p| p.path == project)
            .and_then(|p| p.worktrees.iter().find(|w| w.dir_name == worktree))
            .and_then(|w| w.branch.clone())
            .ok_or_else(|| GithubRefusal::new("not_found", "no such worktree with a branch"))
    }
}

/// `read` over this daemon's own state: its catalog and settings, connected with its own `git`
/// and `gh` (local mode, and older orchestrators), on the blocking pool.
async fn on_state<T: Send + 'static>(
    state: &Arc<DaemonState>,
    read: impl FnOnce(&Reads<'_>) -> Result<T, GithubRefusal> + Send + 'static,
) -> Result<T, GithubRefusal> {
    let state = Arc::clone(state);
    blocking(move || {
        let catalog = state.catalog_snapshot();
        let source_of = |project: &Path| connect(&state, project);
        read(&Reads {
            catalog: &catalog,
            pull_requests: state.pr_status_enabled(),
            issues: state.github_issues_enabled(),
            source_of: &source_of,
        })
    })
    .await
}

/// The answer to `IssueList` from this daemon's own `gh`.
pub async fn issue_list(
    state: &Arc<DaemonState>,
    project: PathBuf,
    search: Option<String>,
) -> Result<OperationResult, GithubRefusal> {
    on_state(state, move |reads| {
        reads.issue_list(&project, search.as_deref())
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
        .filter_map(|d| micold_core::workspaces::naming::ticket(d)?.parse().ok())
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

/// The answer to `ReviewStatus` from this daemon's own `gh`.
pub async fn review_status(
    state: &Arc<DaemonState>,
    project: PathBuf,
) -> Result<OperationResult, GithubRefusal> {
    on_state(state, move |reads| reads.review_status(&project)).await
}

/// The answer to `PrChanges` from this daemon's own `gh`.
pub async fn pr_changes(
    state: &Arc<DaemonState>,
    project: PathBuf,
    number: u64,
) -> Result<OperationResult, GithubRefusal> {
    on_state(state, move |reads| reads.pr_changes(&project, number)).await
}

/// [`pr_changes`] once connected: the diff split per file, rows as `ChangeList` answers them.
fn pr_changes_from(
    source: &(impl PullRequestSource + ?Sized),
    repo: &GithubRepo,
    number: u64,
) -> Result<OperationResult, GithubRefusal> {
    let raw = read_pr_diff(source, repo, number)?;
    let diff = micold_core::review::pr_diff::split_pr_diff(&raw);
    let mut files = Vec::with_capacity(diff.files.len());
    let mut patches = std::collections::BTreeMap::new();
    for pr_file in diff.files {
        patches.insert(pr_file.file.path.clone(), pr_file.patch);
        files.push(pr_file.file);
    }
    let all_ids = micold_core::review::pr_diff::pr_change_ids(&files, &patches);
    let (files, total, omitted) = crate::review::change_reads::map_files(files);
    // Only the listed files' ids: `ids` is capped with `files` (review A M5e4 F1).
    let shown: std::collections::BTreeSet<&str> = files.iter().map(|f| f.path.as_str()).collect();
    let ids = all_ids
        .into_iter()
        .filter(|(path, _)| shown.contains(path.as_str()))
        .map(
            |(path, change)| micold_core::platform::protocol::messages::FileChangeId {
                path: path.as_str().to_owned(),
                change,
            },
        )
        .collect();
    Ok(OperationResult::PrChanges {
        files,
        total,
        omitted,
        ids,
    })
}

/// The answer to `PrHead` from this daemon's own `gh`.
pub async fn pr_head(
    state: &Arc<DaemonState>,
    project: PathBuf,
    worktree: String,
    number: u64,
) -> Result<OperationResult, GithubRefusal> {
    on_state(state, move |reads| {
        let pr = reads.pr_head(&project, &worktree, number)?;
        Ok(OperationResult::PrHead { pr })
    })
    .await
}

/// The answer to `PrFileDiff` from this daemon's own `gh`.
pub async fn pr_file_diff(
    state: &Arc<DaemonState>,
    project: PathBuf,
    worktree: String,
    number: u64,
    path: String,
    force_large: bool,
) -> Result<OperationResult, GithubRefusal> {
    on_state(state, move |reads| {
        reads.pr_file_diff(&project, &worktree, number, &path, force_large)
    })
    .await
}

/// [`pr_head`] once connected: `number` among `branch`'s pull requests, as a send names it.
fn pr_head_from(
    source: &(impl PullRequestSource + ?Sized),
    repo: &GithubRepo,
    branch: &str,
    number: u64,
) -> Result<micold_core::platform::protocol::messages::PrSend, GithubRefusal> {
    let list = source
        .list_branches(
            repo,
            &[branch.to_owned()],
            micold_core::platform::unix_time::unix_secs(),
        )
        .map_err(reading_refusal)?;
    let found = list
        .into_iter()
        .find(|p| p.number == number)
        .ok_or_else(|| {
            GithubRefusal::new(
                "pr_not_found",
                format!("pull request {number} is not one of this branch's"),
            )
        })?;
    Ok(micold_core::platform::protocol::messages::PrSend {
        number,
        title: found.title,
        head_branch: found.head_branch,
        state: found.state,
        current_head: found.head,
    })
}

/// [`pr_file_diff`] once connected. The head is read before and after the diff, so the answer's
/// head is the one the lines came from: a push between the reads is refused `pr_moved`.
fn pr_file_diff_from(
    source: &(impl PullRequestSource + ?Sized),
    repo: &GithubRepo,
    branch: &str,
    number: u64,
    path: &str,
    force_large: bool,
) -> Result<OperationResult, GithubRefusal> {
    let pr = pr_head_from(source, repo, branch, number)?;
    let raw = read_pr_diff(source, repo, number)?;
    let pr_file = micold_core::review::pr_diff::split_pr_diff(&raw)
        .files
        .into_iter()
        .find(|f| f.file.path.as_str() == path)
        .ok_or_else(|| {
            GithubRefusal::new(
                "not_in_pr",
                format!("the file is not in pull request {number}"),
            )
        })?;
    if pr_head_from(source, repo, branch, number)?.current_head != pr.current_head {
        return Err(GithubRefusal::new(
            "pr_moved",
            format!("pull request {number} moved while its diff was read"),
        ));
    }
    let diff = if pr_file.file.large && !force_large {
        ChangeFileDiff::TooLarge {
            added: pr_file.file.added,
            removed: pr_file.file.removed,
        }
    } else {
        crate::review::change_reads::map_diff(micold_core::review::diff::parse_unified(
            &pr_file.patch,
        ))
    };
    if crate::review::change_reads::wire_weight(&diff)
        > crate::review::change_reads::DIFF_WIRE_BUDGET
    {
        return Err(GithubRefusal::new(
            "diff_too_large",
            "the diff is too large to send",
        ));
    }
    Ok(OperationResult::PrFileDiff { diff, pr })
}

/// Pull request `number`'s whole diff; GitHub's 406 is `pr_too_large`.
fn read_pr_diff(
    source: &(impl PullRequestSource + ?Sized),
    repo: &GithubRepo,
    number: u64,
) -> Result<String, GithubRefusal> {
    source
        .diff(repo, number, micold_core::platform::unix_time::unix_secs())
        .map_err(|failure| match failure {
            DiffReadFailure::TooLarge => GithubRefusal::new(
                "pr_too_large",
                format!("GitHub refuses to diff pull request {number}: too large"),
            ),
            DiffReadFailure::Failed(reading) => reading_refusal(reading),
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use micold_core::review::pull_request::{DiffReadFailure, FakePullRequestSource};

    const TWO_FILES: &str = "diff --git a/src/z.rs b/src/z.rs\n\
index 1111111..2222222 100644\n\
--- a/src/z.rs\n\
+++ b/src/z.rs\n\
@@ -1 +1,2 @@\n\
-old\n\
+new\n\
+more\n\
diff --git a/img.png b/img.png\n\
new file mode 100644\n\
index 0000000..3333333\n\
Binary files /dev/null and b/img.png differ\n";

    fn repo() -> GithubRepo {
        GithubRepo::from_remote_url("https://github.com/octo/repo").unwrap()
    }

    #[test]
    fn a_pull_requests_files_are_sorted_by_path_with_their_change_ids() {
        let source = FakePullRequestSource::new().with_diff_answer(TWO_FILES.into());
        let OperationResult::PrChanges {
            files,
            total,
            omitted,
            ids,
        } = pr_changes_from(&source, &repo(), 7).unwrap()
        else {
            panic!("not PrChanges");
        };
        let paths: Vec<&str> = files.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(paths, ["img.png", "src/z.rs"]);
        assert!(files[0].binary);
        assert_eq!((files[1].added, files[1].removed), (2, 1));
        assert_eq!((total, omitted), (2, 0));
        let id_paths: Vec<&str> = ids.iter().map(|i| i.path.as_str()).collect();
        assert_eq!(id_paths, ["img.png", "src/z.rs"]);
        assert_ne!(ids[0].change, ids[1].change);
        assert_eq!(source.diff_calls(), vec![("octo/repo".to_owned(), 7)]);
    }

    #[test]
    fn a_too_large_pull_request_is_refused_pr_too_large() {
        let source = FakePullRequestSource::new().with_diff_failure(DiffReadFailure::TooLarge);
        assert_eq!(
            pr_changes_from(&source, &repo(), 7).unwrap_err().code,
            "pr_too_large"
        );
    }

    #[test]
    fn a_failed_diff_read_carries_the_readings_code() {
        let source = FakePullRequestSource::new()
            .with_diff_failure(DiffReadFailure::Failed(ReadingFailure::Unavailable));
        assert_eq!(
            pr_changes_from(&source, &repo(), 7).unwrap_err().code,
            "github_unavailable"
        );
    }

    #[tokio::test]
    async fn pull_request_status_off_refuses_github_disabled_without_asking_github() {
        let state = Arc::new(DaemonState::new(
            crate::platform::catalog::Catalog::ephemeral(),
        ));
        state.set_pr_status_enabled(false).unwrap();
        let refusal = pr_changes(&state, PathBuf::from("/nowhere"), 7)
            .await
            .unwrap_err();
        assert_eq!(refusal.code, "github_disabled");
    }

    fn branch_pr(number: u64) -> micold_core::review::pull_request::BranchPullRequest {
        micold_core::review::pull_request::BranchPullRequest {
            number,
            title: "Parity".into(),
            url: "https://github.com/octo/repo/pull/7".into(),
            state: micold_core::review::pull_request::BranchPrState::Open,
            created_at: "2026-12-03T00:00:00Z".into(),
            base: "main".into(),
            head: "ab".repeat(20),
            head_branch: "feat/x".into(),
            checks: CheckStatus::None,
        }
    }

    #[test]
    fn a_pull_requests_head_comes_from_its_branchs_list() {
        let source = FakePullRequestSource::new().with_list_answer(vec![branch_pr(7)]);
        let pr = pr_head_from(&source, &repo(), "feat/x", 7).unwrap();
        assert_eq!(
            (pr.number, pr.head_branch.as_str(), pr.current_head.clone()),
            (7, "feat/x", "ab".repeat(20))
        );
        assert_eq!(pr.title, "Parity");
        assert_eq!(
            source.list_calls(),
            vec![("octo/repo".to_owned(), vec!["feat/x".to_owned()])]
        );
    }

    #[test]
    fn a_number_not_among_the_branchs_pull_requests_is_pr_not_found() {
        let source = FakePullRequestSource::new().with_list_answer(vec![branch_pr(8)]);
        assert_eq!(
            pr_head_from(&source, &repo(), "feat/x", 7)
                .unwrap_err()
                .code,
            "pr_not_found"
        );
        let failing = FakePullRequestSource::new().with_list_failure(ReadingFailure::Unavailable);
        assert_eq!(
            pr_head_from(&failing, &repo(), "feat/x", 7)
                .unwrap_err()
                .code,
            "github_unavailable"
        );
    }

    #[test]
    fn a_files_diff_comes_with_the_head_it_was_read_at() {
        let source = FakePullRequestSource::new()
            .with_list_answer(vec![branch_pr(7)])
            .with_list_answer(vec![branch_pr(7)])
            .with_list_answer(vec![branch_pr(7)])
            .with_list_answer(vec![branch_pr(7)])
            .with_diff_answer(TWO_FILES.into())
            .with_diff_answer(TWO_FILES.into());
        let OperationResult::PrFileDiff { diff, pr } =
            pr_file_diff_from(&source, &repo(), "feat/x", 7, "src/z.rs", false).unwrap()
        else {
            panic!("not PrFileDiff");
        };
        assert_eq!(pr.current_head, "ab".repeat(20));
        let micold_core::platform::protocol::messages::ChangeFileDiff::Text { hunks } = diff else {
            panic!("not a text diff");
        };
        let texts: Vec<&str> = hunks[0].lines.iter().map(|l| l.text.as_str()).collect();
        assert_eq!(texts, ["old", "new", "more"]);
        let OperationResult::PrFileDiff { diff, .. } =
            pr_file_diff_from(&source, &repo(), "feat/x", 7, "img.png", false).unwrap()
        else {
            panic!("not PrFileDiff");
        };
        assert_eq!(
            diff,
            micold_core::platform::protocol::messages::ChangeFileDiff::Binary
        );
    }

    #[test]
    fn a_file_outside_the_pull_request_is_not_in_pr() {
        let source = FakePullRequestSource::new()
            .with_list_answer(vec![branch_pr(7)])
            .with_diff_answer(TWO_FILES.into());
        assert_eq!(
            pr_file_diff_from(&source, &repo(), "feat/x", 7, "src/a.rs", false)
                .unwrap_err()
                .code,
            "not_in_pr"
        );
        let too_large = FakePullRequestSource::new()
            .with_list_answer(vec![branch_pr(7)])
            .with_diff_failure(DiffReadFailure::TooLarge);
        assert_eq!(
            pr_file_diff_from(&too_large, &repo(), "feat/x", 7, "src/z.rs", false)
                .unwrap_err()
                .code,
            "pr_too_large"
        );
    }

    #[test]
    fn an_unknown_pull_request_reads_no_diff() {
        let source = FakePullRequestSource::new()
            .with_list_answer(vec![])
            .with_diff_answer(TWO_FILES.into());
        assert_eq!(
            pr_file_diff_from(&source, &repo(), "feat/x", 7, "src/z.rs", false)
                .unwrap_err()
                .code,
            "pr_not_found"
        );
        assert!(source.diff_calls().is_empty());
    }

    #[tokio::test]
    async fn the_head_and_file_reads_are_github_disabled_while_pull_request_status_is_off() {
        let state = Arc::new(DaemonState::new(
            crate::platform::catalog::Catalog::ephemeral(),
        ));
        state.set_pr_status_enabled(false).unwrap();
        let head = pr_head(&state, PathBuf::from("/nowhere"), "wt".into(), 7).await;
        assert_eq!(head.unwrap_err().code, "github_disabled");
        let diff = pr_file_diff(
            &state,
            PathBuf::from("/nowhere"),
            "wt".into(),
            7,
            "a".into(),
            false,
        );
        assert_eq!(diff.await.unwrap_err().code, "github_disabled");
    }

    #[test]
    fn a_push_between_the_head_and_the_diff_is_pr_moved() {
        let mut moved = branch_pr(7);
        moved.head = "cd".repeat(20);
        let source = FakePullRequestSource::new()
            .with_list_answer(vec![branch_pr(7)])
            .with_list_answer(vec![moved])
            .with_diff_answer(TWO_FILES.into());
        assert_eq!(
            pr_file_diff_from(&source, &repo(), "feat/x", 7, "src/z.rs", false)
                .unwrap_err()
                .code,
            "pr_moved"
        );
    }

    /// One added file of `lines` lines of `width` characters.
    fn added_file(lines: usize, width: usize) -> String {
        let mut raw = format!(
            "diff --git a/big.txt b/big.txt\nnew file mode 100644\nindex 0000000..1111111\n\
--- /dev/null\n+++ b/big.txt\n@@ -0,0 +1,{lines} @@\n"
        );
        for _ in 0..lines {
            raw.push('+');
            raw.push_str(&"x".repeat(width));
            raw.push('\n');
        }
        raw
    }

    #[test]
    fn a_large_file_is_too_large_unless_forced_and_over_the_wire_budget_refused() {
        let lines = micold_core::review::limits::MAX_CHANGED_LINES as usize + 1;
        let script = |raw: &str| {
            FakePullRequestSource::new()
                .with_list_answer(vec![branch_pr(7)])
                .with_list_answer(vec![branch_pr(7)])
                .with_diff_answer(raw.to_owned())
        };
        let big = added_file(lines, 1);
        let OperationResult::PrFileDiff { diff, .. } =
            pr_file_diff_from(&script(&big), &repo(), "feat/x", 7, "big.txt", false).unwrap()
        else {
            panic!("not PrFileDiff");
        };
        assert!(matches!(diff, ChangeFileDiff::TooLarge { .. }), "{diff:?}");
        let forced =
            pr_file_diff_from(&script(&big), &repo(), "feat/x", 7, "big.txt", true).unwrap();
        assert!(matches!(
            forced,
            OperationResult::PrFileDiff {
                diff: ChangeFileDiff::Text { .. },
                ..
            }
        ));
        let width = crate::review::change_reads::DIFF_WIRE_BUDGET / lines + 1;
        let huge = added_file(lines, width);
        assert_eq!(
            pr_file_diff_from(&script(&huge), &repo(), "feat/x", 7, "big.txt", true)
                .unwrap_err()
                .code,
            "diff_too_large"
        );
    }

    #[tokio::test]
    async fn an_unknown_worktree_is_not_found() {
        let state = Arc::new(DaemonState::new(
            crate::platform::catalog::Catalog::ephemeral(),
        ));
        state.set_pr_status_enabled(true).unwrap();
        let head = pr_head(&state, PathBuf::from("/nowhere"), "wt".into(), 7).await;
        assert_eq!(head.unwrap_err().code, "not_found");
    }
}
