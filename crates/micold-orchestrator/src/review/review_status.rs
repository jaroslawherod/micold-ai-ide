//! The pull request, check and issue status of a project's worktrees (#2061 M4c1).
//!
//! Pull request rows are read whatever the project's tracker is; issue rows only when it is
//! *GitHub issues*, or none is set and the daemon's own switch decides (#2341).

use micold_core::platform::client_api::messages::{
    ChecksState, IssueStatus, LocationReview, PullRequest, PullRequestState, ReviewDecision,
};
use micold_core::platform::protocol::messages as wire;
use micold_core::platform::protocol::messages::{ClientMsg, OperationResult};
use micold_core::workspaces::project_registry::TrackerKind;

use crate::fleet::ask::no_answer;
use crate::fleet::directory::{find_project, location_id, ApiError, REQ};
use crate::trackers::github_api::Issues;
use crate::trackers::host::{effective_tracker, EffectiveTracker, GithubReads, Registry};

/// The rows, and whether pull requests and issues were read.
pub(crate) type ReviewListing = (Vec<LocationReview>, bool, bool);

/// The status of `project`'s worktrees on `daemon`.
pub(crate) async fn run<H: GithubReads + Registry>(
    host: &H,
    daemon: &str,
    project: &str,
) -> Result<ReviewListing, ApiError> {
    let (mut link, catalog) = host.open(daemon).await?;
    let found = find_project(&catalog, project)?;
    let from = match effective_tracker(host, &found.identity).await? {
        EffectiveTracker::Daemon => Issues::DaemonSwitch,
        EffectiveTracker::Registry { tracker, .. } => match tracker.kind {
            TrackerKind::GithubIssues => Issues::Tracker(tracker.github.repository),
            TrackerKind::Jira | TrackerKind::None => Issues::Off,
        },
    };
    let ask = ClientMsg::ReviewStatus {
        req: REQ,
        project: found.path.clone(),
    };
    let OperationResult::ReviewStatus {
        rows,
        pull_requests,
        issues,
    } = host.github_read(&mut link, &ask, from).await?
    else {
        return Err(no_answer("review status"));
    };
    let rows = rows
        .into_iter()
        .map(|row| LocationReview {
            location: location_id(project, Some(&row.dir_name)),
            branch: row.branch,
            pull_request: row.pull_request.map(pull_request),
            issue: row.issue.map(|i| IssueStatus {
                number: i.number,
                open: i.open,
            }),
        })
        .collect();
    Ok((rows, pull_requests, issues))
}

fn pull_request(pr: wire::PullRequestRow) -> PullRequest {
    PullRequest {
        number: pr.number,
        title: pr.title,
        url: pr.url,
        state: match pr.state {
            wire::PullRequestState::Open => PullRequestState::Open,
            wire::PullRequestState::Draft => PullRequestState::Draft,
            wire::PullRequestState::Merged => PullRequestState::Merged,
            wire::PullRequestState::Closed => PullRequestState::Closed,
        },
        checks: match pr.checks {
            wire::ChecksState::None => ChecksState::None,
            wire::ChecksState::Pending => ChecksState::Pending,
            wire::ChecksState::Passing => ChecksState::Passing,
            wire::ChecksState::Failing => ChecksState::Failing,
        },
        review: match pr.review {
            wire::ReviewDecision::None => ReviewDecision::None,
            wire::ReviewDecision::Approved => ReviewDecision::Approved,
            wire::ReviewDecision::ChangesRequested => ReviewDecision::ChangesRequested,
            wire::ReviewDecision::ReviewRequired => ReviewDecision::ReviewRequired,
        },
        conflict: pr.conflict,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fleet::ask::fixtures::PROJECT;
    use crate::trackers::host::fixtures::Tracked;

    async fn issues_from(host: Tracked) -> Issues {
        let (rows, pull_requests, _) = run(&host, "d", PROJECT).await.unwrap();
        assert_eq!(rows[0].location, format!("{PROJECT}#feat"));
        assert!(pull_requests, "read whatever the tracker is");
        let mut read = host.read_from();
        assert_eq!(read.len(), 1);
        read.remove(0)
    }

    fn status(kind: Option<TrackerKind>) -> Tracked {
        Tracked::new(kind, |_| {
            Ok(OperationResult::ReviewStatus {
                rows: vec![wire::WorktreeReview {
                    dir_name: "feat".into(),
                    branch: "feat".into(),
                    pull_request: None,
                    issue: None,
                }],
                pull_requests: true,
                issues: false,
            })
        })
    }

    #[tokio::test]
    async fn issue_rows_follow_the_projects_tracker_and_pull_requests_do_not() {
        assert_eq!(issues_from(status(None)).await, Issues::DaemonSwitch);
        let github = issues_from(status(Some(TrackerKind::GithubIssues))).await;
        assert_eq!(github, Issues::Tracker(None));
        assert_eq!(
            issues_from(status(Some(TrackerKind::Jira))).await,
            Issues::Off
        );
        assert_eq!(
            issues_from(status(Some(TrackerKind::None))).await,
            Issues::Off
        );
    }
}
