//! A project's open GitHub issues, or the hits for a search (#2061 M4c1).
//!
//! They are read from where the project's tracker says (#2341): the repository entered for *GitHub
//! issues*, or, with no tracker set, what the serving daemon's switch and the remote say. A project
//! on another tracker, or on none, is refused.

use micold_core::platform::client_api::messages::GithubIssue;
use micold_core::platform::protocol::messages::{ClientMsg, OperationResult};
use micold_core::workspaces::project_registry::TrackerKind;

use super::github_api::Issues;
use super::host::{effective_tracker, tracker_refusal, EffectiveTracker, GithubReads, Registry};
use crate::fleet::ask::no_answer;
use crate::fleet::directory::{find_project, ApiError, REQ};

/// The issues, GitHub's count, and whether every open issue is held.
pub(crate) type IssueListing = (Vec<GithubIssue>, u64, bool);

/// The open issues of `project`, or those `search` hits.
pub(crate) async fn run<H: GithubReads + Registry>(
    host: &H,
    daemon: &str,
    project: &str,
    search: Option<String>,
) -> Result<IssueListing, ApiError> {
    let (mut link, catalog) = host.open(daemon).await?;
    let found = find_project(&catalog, project)?;
    let from = match effective_tracker(host, &found.identity).await? {
        EffectiveTracker::Daemon => Issues::DaemonSwitch,
        EffectiveTracker::Registry { tracker, .. } => match tracker.kind {
            TrackerKind::GithubIssues => Issues::Tracker(tracker.github.repository),
            other => return Err(tracker_refusal(other)),
        },
    };
    let list = ClientMsg::IssueList {
        req: REQ,
        project: found.path.clone(),
        search,
    };
    let OperationResult::Issues {
        issues,
        total_open,
        complete,
    } = host.github_read(&mut link, &list, from).await?
    else {
        return Err(no_answer("issue list"));
    };
    let issues = issues
        .into_iter()
        .map(|i| GithubIssue {
            number: i.number,
            title: i.title,
            labels: i.labels,
            updated_at: i.updated_at,
            author: i.author,
            body: i.body,
        })
        .collect();
    Ok((issues, total_open, complete))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fleet::ask::fixtures::PROJECT;
    use crate::trackers::host::fixtures::Tracked;

    fn listing(kind: Option<TrackerKind>) -> Tracked {
        Tracked::new(kind, |ask| {
            let ClientMsg::IssueList { search, .. } = ask else {
                panic!("{ask:?}")
            };
            assert_eq!(search.as_deref(), Some("cart"));
            Ok(OperationResult::Issues {
                issues: Vec::new(),
                total_open: 12,
                complete: false,
            })
        })
    }

    #[tokio::test]
    async fn issues_come_from_the_projects_tracker_and_another_tracker_is_refused() {
        let search = || Some("cart".to_owned());
        for (kind, from) in [
            (None, Issues::DaemonSwitch),
            (Some(TrackerKind::GithubIssues), Issues::Tracker(None)),
        ] {
            let host = listing(kind);
            let listed = run(&host, "d", PROJECT, search()).await;
            assert_eq!(listed, Ok((Vec::new(), 12, false)));
            assert_eq!(host.read_from(), [from]);
        }
        for (kind, reason) in [
            (TrackerKind::Jira, "tracker_other"),
            (TrackerKind::None, "tracker_none"),
        ] {
            let host = listing(Some(kind));
            let refused = run(&host, "d", PROJECT, search()).await.unwrap_err();
            assert_eq!(refused.reason.as_deref(), Some(reason));
            assert!(host.read_from().is_empty());
        }
    }
}
