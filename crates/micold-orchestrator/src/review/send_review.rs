//! Type a location's drafts, of the working tree or of a pull request, into its session (#2061
//! M5e3, M5e6b).

use micold_core::platform::protocol::messages::{ClientMsg, OperationResult, PrSend};

use super::entry::{self, Known, ReviewEntry};
use super::host::{no_pull_request, numbered, open_location, Opened};
use crate::fleet::ask::{no_answer, DaemonAsk};
use crate::fleet::directory::{ApiError, REQ};
use crate::trackers::github_api::Issues;
use crate::trackers::host::GithubReads;

/// Send `location`'s drafts, those of pull request `pr` when it is given; the entry read after it.
pub(crate) async fn run<H: GithubReads + DaemonAsk>(
    host: &H,
    daemon: &str,
    project: &str,
    location: &str,
    pr: Option<u64>,
) -> Result<ReviewEntry, ApiError> {
    let mut at = open_location(host, daemon, project, location).await?;
    let pr = match pr {
        None => None,
        Some(number) => Some(pr_head(host, &mut at, number).await?),
    };
    let send = ClientMsg::ReviewSend {
        req: REQ,
        project: at.project.clone(),
        worktree_dir: at.worktree.clone().unwrap_or_default(),
        outdated: Vec::new(),
        pr,
    };
    entry::change(host, at, send, Known::default()).await
}

/// Pull request `number` of the worktree's branch, as a send names it.
pub(crate) async fn pr_head<H: GithubReads>(
    host: &H,
    at: &mut Opened<H::Link>,
    number: u64,
) -> Result<PrSend, ApiError> {
    let ask = ClientMsg::PrHead {
        req: REQ,
        number: numbered(number)?,
        project: at.project.clone(),
        worktree: at.worktree.clone().ok_or_else(no_pull_request)?,
    };
    let read = host.github_read(&mut at.link, &ask, Issues::DaemonSwitch);
    match read.await? {
        OperationResult::PrHead { pr } => Ok(pr),
        _ => Err(no_answer("pull request head")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fleet::ask::fixtures::PROJECT;
    use crate::review::entry::fixtures::marked;
    use crate::trackers::host::fixtures::{pr_send, Tracked};

    #[tokio::test]
    async fn a_pull_requests_send_names_its_head_now_and_the_root_has_none() {
        let host = Tracked::new(None, |ask| {
            Ok(match ask {
                ClientMsg::PrHead { number, .. } => OperationResult::PrHead {
                    pr: pr_send(*number),
                },
                ClientMsg::ReviewSend { .. } => OperationResult::Ack,
                _ => marked(&[]),
            })
        });
        let at = format!("{PROJECT}#feat");
        run(&host, "d", PROJECT, &at, Some(7)).await.unwrap();
        let root = format!("{PROJECT}#");
        run(&host, "d", PROJECT, &root, None).await.unwrap();
        let sent: Vec<_> = host
            .daemon
            .asked()
            .into_iter()
            .filter_map(|ask| match ask {
                ClientMsg::ReviewSend { pr, .. } => Some(pr),
                _ => None,
            })
            .collect();
        assert_eq!(sent, [Some(pr_send(7)), None]);
        for (location, pr) in [(root, 7), (at, 0)] {
            let refused = run(&host, "d", PROJECT, &location, Some(pr)).await;
            let reason = refused.unwrap_err().reason;
            assert_eq!(reason.as_deref(), Some("invalid_input"));
        }
        assert_eq!(host.daemon.asked().len(), 5);
    }
}
