//! One file's diff in a pull request, read for a worktree's branch, with the head it was read at
//! (#2061 M5e6b).

use micold_core::platform::client_api::messages::{FileDiff, PrHead, PullRequestState};
use micold_core::platform::protocol::messages::{ClientMsg, OperationResult};
use micold_core::review::pull_request::BranchPrState;

use super::host::{no_pull_request, numbered, open_location, web_diff};
use crate::fleet::ask::no_answer;
use crate::fleet::directory::{ApiError, REQ};
use crate::trackers::github_api::Issues;
use crate::trackers::host::GithubReads;

/// The file of a pull request whose diff is asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PrFileRequest {
    /// The pull request's number.
    pub(crate) pr: u64,
    /// The file's path, relative to the repository.
    pub(crate) path: String,
    /// Send a diff over the size limits too.
    pub(crate) force_large: bool,
}

/// The diff of `file` for the branch of the worktree at `location`.
pub(crate) async fn run<H: GithubReads>(
    host: &H,
    daemon: &str,
    project: &str,
    location: &str,
    file: PrFileRequest,
) -> Result<(FileDiff, PrHead), ApiError> {
    let number = numbered(file.pr)?;
    let mut at = open_location(host, daemon, project, location).await?;
    let ask = ClientMsg::PrFileDiff {
        req: REQ,
        project: at.project,
        worktree: at.worktree.ok_or_else(no_pull_request)?,
        number,
        path: file.path,
        force_large: file.force_large,
    };
    let read = host
        .github_read(&mut at.link, &ask, Issues::DaemonSwitch)
        .await?;
    let OperationResult::PrFileDiff { diff, pr } = read else {
        return Err(no_answer("pull request file diff"));
    };
    let head = PrHead {
        number: pr.number,
        title: pr.title,
        head_branch: pr.head_branch,
        state: match pr.state {
            BranchPrState::Open => PullRequestState::Open,
            BranchPrState::Draft => PullRequestState::Draft,
            BranchPrState::Merged => PullRequestState::Merged,
            BranchPrState::Closed => PullRequestState::Closed,
        },
        head_commit: pr.current_head,
    };
    Ok((web_diff(diff), head))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fleet::ask::fixtures::PROJECT;
    use crate::trackers::host::fixtures::{pr_send, Tracked};
    use micold_core::platform::protocol::messages::ChangeFileDiff;

    #[tokio::test]
    async fn a_diff_comes_with_its_head_and_only_a_worktree_has_a_pull_request() {
        let host = Tracked::new(None, |_| {
            Ok(OperationResult::PrFileDiff {
                diff: ChangeFileDiff::Binary,
                pr: pr_send(7),
            })
        });
        let file = |pr| PrFileRequest {
            pr,
            path: "a.rs".into(),
            force_large: false,
        };
        let at = format!("{PROJECT}#feat");
        let (diff, head) = run(&host, "d", PROJECT, &at, file(7)).await.unwrap();
        assert_eq!((diff, head.number), (FileDiff::Binary, 7));
        assert_eq!(head.head_commit, pr_send(7).current_head);
        for (location, pr) in [(format!("{PROJECT}#"), 7), (at, 0)] {
            let refused = run(&host, "d", PROJECT, &location, file(pr)).await;
            let reason = refused.unwrap_err().reason;
            assert_eq!(reason.as_deref(), Some("invalid_input"));
        }
        assert_eq!(host.daemon.asked().len(), 1);
    }
}
