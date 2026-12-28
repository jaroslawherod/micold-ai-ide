//! Delete a worktree of a project with its branch, stopping its sessions (#2778 M2).

use micold_core::platform::client_api::messages::ErrorCode;
use micold_core::platform::mcp::peer::WORKTREE_DEADLINE;
use micold_core::platform::protocol::messages::ClientMsg;

use crate::fleet::ask::{open_project, DaemonAsk};
use crate::fleet::directory::{ApiError, REQ};

/// Delete the worktree at `location`; the project root is no worktree.
pub(crate) async fn run<H: DaemonAsk>(
    host: &H,
    daemon: &str,
    project: &str,
    location: &str,
) -> Result<(), ApiError> {
    let dir_name = location
        .strip_prefix(project)
        .and_then(|rest| rest.strip_prefix('#'))
        .filter(|dir| !dir.is_empty())
        .ok_or_else(|| ApiError::new(ErrorCode::NotFound, format!("no location {location}")))?
        .to_owned();
    let (mut link, project) = open_project(host, daemon, project).await?;
    let request = ClientMsg::WorktreeDelete {
        req: REQ,
        project,
        dir_name,
        stop_sessions: true,
        delete_branch: true,
    };
    host.ask(&mut link, &request, WORKTREE_DEADLINE).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fleet::ask::fixtures::{Scripted, PROJECT};
    use micold_core::platform::protocol::messages::OperationResult;

    #[tokio::test]
    async fn a_worktree_goes_with_its_branch_and_the_project_root_never_does() {
        let host = Scripted::new(|_| Ok(OperationResult::Ack));
        run(&host, "d", PROJECT, &format!("{PROJECT}#feat"))
            .await
            .unwrap();
        for location in [format!("{PROJECT}#"), "other#feat".to_owned()] {
            let refused = run(&host, "d", PROJECT, &location).await.unwrap_err();
            assert_eq!(refused.code, ErrorCode::NotFound);
        }
        let asked = host.asked();
        assert_eq!(asked.len(), 1);
        assert!(matches!(
            &asked[0],
            ClientMsg::WorktreeDelete { dir_name, stop_sessions: true, delete_branch: true, .. }
                if dir_name == "feat"
        ));
    }
}
