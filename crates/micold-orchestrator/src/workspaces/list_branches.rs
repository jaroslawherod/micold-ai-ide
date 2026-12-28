//! The branches a worktree of a project can be created on (#2061 M4a).

use micold_core::platform::client_api::messages::Branch;
use micold_core::platform::protocol::messages::{ClientMsg, OperationResult};
use micold_core::workspaces::worktree::BranchOrigin;

use crate::fleet::ask::{no_answer, open_project, DaemonAsk};
use crate::fleet::directory::{ApiError, REQ};
use crate::fleet::list::LIST_DEADLINE;

/// `project`'s branches, each saying whether something blocks a worktree on it.
pub(crate) async fn run<H: DaemonAsk>(
    host: &H,
    daemon: &str,
    project: &str,
) -> Result<Vec<Branch>, ApiError> {
    let (mut link, project) = open_project(host, daemon, project).await?;
    let list = ClientMsg::BranchList { req: REQ, project };
    let OperationResult::BranchList { candidates } =
        host.ask(&mut link, &list, LIST_DEADLINE).await?
    else {
        return Err(no_answer("branch list"));
    };
    Ok(candidates
        .into_iter()
        .map(|c| Branch {
            blocked: !c.is_available(),
            remote: match c.origin {
                BranchOrigin::Local => None,
                BranchOrigin::Remote { remote } => Some(remote),
            },
            name: c.name,
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fleet::ask::fixtures::{Scripted, PROJECT};
    use micold_core::platform::client_api::messages::ErrorCode;
    use micold_core::workspaces::worktree::{BlockReason, BranchCandidate};

    #[tokio::test]
    async fn a_branch_that_is_checked_out_is_listed_as_blocked() {
        let host = Scripted::new(|_| {
            let blocked_by = Some(BlockReason::CheckedOutInProjectRoot);
            let remote = "origin".to_owned();
            let candidate = |name: &str, origin, blocked_by| BranchCandidate {
                name: name.into(),
                origin,
                blocked_by,
            };
            Ok(OperationResult::BranchList {
                candidates: vec![
                    candidate("main", BranchOrigin::Local, blocked_by),
                    candidate("feat", BranchOrigin::Remote { remote }, None),
                ],
            })
        });
        let branches = run(&host, "d", PROJECT).await.unwrap();
        let seen: Vec<_> = branches
            .iter()
            .map(|b| (b.name.as_str(), b.remote.as_deref(), b.blocked))
            .collect();
        assert_eq!(
            seen,
            [("main", None, true), ("feat", Some("origin"), false)]
        );
        let unknown = run(&host, "d", "nope").await.unwrap_err();
        assert_eq!(unknown.code, ErrorCode::NotFound);
    }
}
